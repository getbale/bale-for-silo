//! An open film: its worker looks at the engine ten times a second and right after each command, and tells the host what
//! changed.

use std::sync::{Arc, Mutex};

use bale_core::film_order::Asked;
use bale_core::film_order::watch::{Change, Goes, Told, Watch};
use bale_core::smoothness::{NativePlaybackStall, SmoothnessEvent, SmoothnessMeter};

use super::notice::News;
#[cfg(feature = "debug-probes")]
use super::probes::{self, NetworkWaits};
use super::shared::{Shared, lock, now, seconds};

pub struct Running {
    film: Arc<Shared>,
    watch: Watch,
    /// The visit's, for every film of it.
    meter: Arc<Mutex<SmoothnessMeter>>,
    /// The last play or pause that the engine has heard.
    done: Asked,
    #[cfg(feature = "debug-probes")]
    network: NetworkWaits,
    /// Every event of the engine's gets a line of its own.
    #[cfg(feature = "debug-probes")]
    pub logs_events: bool,
}

impl Running {
    /// The engine is about to open.
    pub fn new(film: &Arc<Shared>, meter: Arc<Mutex<SmoothnessMeter>>) -> Self {
        stalled(film, lock(&meter).begin_mount(seconds()));
        Self {
            film: Arc::clone(film),
            watch: Watch::default(),
            meter,
            done: Asked::NOTHING,
            #[cfg(feature = "debug-probes")]
            network: NetworkWaits::new(film),
            #[cfg(feature = "debug-probes")]
            logs_events: false,
        }
    }

    pub fn look(&mut self) {
        let changes = self.see();
        self.tell(changes);
        self.film.flush_guard();
        #[cfg(feature = "debug-probes")]
        probes::log_notes(&self.film);
    }

    pub fn play(&mut self, asked: Asked) {
        self.observe(SmoothnessEvent::Play);
        self.film.with_session(|session| session.play());
        self.done = asked;
        self.look();
    }

    pub fn pause(&mut self, asked: Asked) {
        self.observe(SmoothnessEvent::Pause);
        self.film.with_session(|session| session.pause());
        self.done = asked;
        self.look();
    }

    /// A stall that ends here ends before the command, so the engine is looked at first.
    fn observe(&mut self, event: SmoothnessEvent) {
        self.look();
        stalled(
            &self.film,
            lock(&self.meter).observe(event, seconds(), false),
        );
    }

    /// The host hears [`News::SeekLanded`] of a place where the film is already, as of any other. Err: the engine's number
    /// for why it doesn't seek.
    pub fn seek(&mut self, target: f64) -> Result<(), i32> {
        let state = self.film.with_session(|session| session.state()).flatten();
        let position = state.unwrap_or(*self.watch.last()).position;
        let position = if position.is_finite() {
            position.max(0.0)
        } else {
            0.0
        };
        let goes = Watch::goes(target, position);
        #[cfg(feature = "debug-probes")]
        self.film.log(&probes::seek_line(target, position, goes));
        let Goes::To(target) = goes else {
            self.film.goes_to(None);
            self.film.tell(News::SeekLanded);
            return Ok(());
        };
        self.watch.begins_seek();
        let changes = self.see();
        let stall = self.watch.seeks(now(), &mut lock(&self.meter));
        stalled(&self.film, stall);
        let answer = self.film.with_session(|session| session.seek(target));
        self.film.goes_to(None);
        // The host asks for the film's place when it hears of a seek, so the engine has to be on its way by then.
        self.tell(changes);
        match answer {
            Some(answer) if answer < 0 => {
                self.watch.seek_failed(now(), &mut lock(&self.meter));
                Err(answer)
            }
            _ => Ok(()),
        }
    }

    /// Right before the engine closes. Nobody hears of this look but the meter.
    pub fn end(&mut self) {
        self.see();
        let ended = lock(&self.meter).observe(SmoothnessEvent::Ended, seconds(), false);
        stalled(&self.film, ended);
    }

    fn see(&mut self) -> Vec<Change> {
        let read = |session: &super::engine::Session| Some((session.state()?, session.events()));
        let Some((state, events)) = self.film.with_session(read).flatten() else {
            return Vec::new();
        };
        #[cfg(feature = "debug-probes")]
        probes::log_events(&self.film, events.as_ref(), &state, self.logs_events);
        let now = now();
        let told = events.as_ref().map_or_else(Told::default, |events| Told {
            events: events.all(),
            seconds: events.seconds,
            lost: events.lost,
            waits_for_network: false,
        });
        #[cfg(feature = "debug-probes")]
        let told = Told {
            waits_for_network: self.network.waits(),
            ..told
        };
        let film = &self.film;
        let mut changes = (self.watch).look(state, told, now, &mut lock(&self.meter), |stall| {
            stalled(film, Some(stall));
        });
        // What the host is to see knows of commands that the engine hasn't heard yet.
        changes.retain(|change| !matches!(change, Change::Runs(_)));
        let runs = self.watch.runs();
        if film.saw(*self.watch.last(), runs, self.done, now.seconds) {
            let is_end = |change: &Change| matches!(change, Change::Failed | Change::Ended);
            let end = changes.iter().position(is_end);
            changes.insert(end.unwrap_or(changes.len()), Change::Runs(film.runs()));
        }
        changes
    }

    fn tell(&self, changes: Vec<Change>) {
        let film = &self.film;
        for change in changes {
            match change {
                Change::PictureSize => film.tell(News::PictureSize),
                Change::WaitBegan => film.tell(News::WaitBegan(seconds())),
                Change::WaitEnded => film.tell(News::WaitEnded(seconds())),
                Change::SeekLanded => film.tell(News::SeekLanded),
                Change::Failed => film.tell(News::Broke),
                Change::Ended => film.tell(News::Ended),
                Change::Runs(runs) => film.tell(News::Runs(runs)),
                Change::ClockStopped(true) => {
                    film.log("engine: clock stopped without a waiting event");
                }
                Change::ClockStopped(false) => film.log("engine: clock no longer stopped"),
                Change::LostEvents(lost) => {
                    film.log(&format!("engine: smoothness event overflow lost={lost}"));
                }
            }
        }
    }
}

/// Only debug builds log a stall.
fn stalled(film: &Shared, stall: Option<NativePlaybackStall>) {
    #[cfg(feature = "debug-probes")]
    if let Some(stall) = stall {
        film.log(&probes::stall_line(&stall));
    }
    #[cfg(not(feature = "debug-probes"))]
    let _ = (film, stall);
}
