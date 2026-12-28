//! The seek that has to land in time (`bale_core::seek_watchdog`). The first one of an attempt that doesn't is mounted anew at
//! its place. A later one is a failure.

use bale_core::seek_watchdog::{Action, Facts};

use super::errors;
use super::opening::OpenFilm;
use super::pipeline::{Flow, Input, Next, Who};
use super::recovering::{Failed, Recover, show_failure};
use super::starting::no_failure;
use super::world::ControlsNews;
use super::{PlayerFlow, Turn, capital, timeline};
use crate::player_face::facts::Media;

/// A seek of the player's own.
pub struct WatchedSeek {
    attempt: u64,
    film: u64,
    /// A second of the film.
    target: f64,
    is_paused: bool,
    has_landed: bool,
}

impl PlayerFlow {
    /// The player's clock is about to move. A seek that is still watched gives way. False: a debug switch swallows this one.
    pub(super) fn begin_watching_seek(
        &mut self,
        turn: &mut Turn<'_>,
        film: u64,
        player: f64,
        target: f64,
        is_paused: bool,
    ) -> bool {
        let from = turn.world.film(film).position;
        let budget = turn.world.debug().seek_watchdog_ms;
        let Some(attempt) = self.attempt.as_mut() else {
            return true;
        };
        (attempt.seek_watchdog).begin(turn.ms, budget, from, player);
        self.watched_seek = Some(WatchedSeek {
            attempt: attempt.number,
            film,
            target,
            is_paused,
            has_landed: false,
        });
        if turn.world.take_seek_hang() {
            let line = "player: debug seek-watchdog hang: this seek never reaches the source";
            self.say(turn, line);
            return false;
        }
        true
    }

    pub(super) fn watched_seek_landed(&mut self, film: u64) {
        if let Some(watched) = self.watched_seek.as_mut().filter(|w| w.film == film) {
            watched.has_landed = true;
        }
    }

    pub(super) fn stop_watching_seek(&mut self) {
        self.watched_seek = None;
    }

    /// The place of a seek that hasn't landed yet: the clock isn't there.
    pub(super) fn unlanded_seek(&self) -> Option<f64> {
        let watched = self.watched_seek.as_ref().filter(|w| !w.has_landed)?;
        self.mount(watched.film)?;
        Some(watched.target)
    }

    pub(super) fn update_seek_watchdog(&mut self, turn: &mut Turn<'_>) {
        let Some(watched) = self.watched_seek.as_ref() else {
            return;
        };
        let (film, target) = (watched.film, watched.target);
        let (is_paused, completed) = (watched.is_paused, watched.has_landed);
        let is_sound = self.mount(film).is_some_and(|media| !media.has_failed);
        let ended = !is_sound || !self.is_current(film);
        let now = turn.world.film(film);
        let facts = Facts {
            completed,
            ended,
            offline: turn.is_offline,
            // Whatever has the film gets to finish. A seek's own wait ends before this one.
            deferred: self.pipeline.is_busy(),
        };
        let watching = watched.attempt;
        let attempt = self.attempt.as_mut().filter(|a| a.number == watching);
        let Some(attempt) = attempt else {
            return self.stop_watching_seek();
        };
        let clock = if ended { f64::NAN } else { now.position };
        let action = attempt.seek_watchdog.update(turn.ms, facts, clock);
        if !attempt.seek_watchdog.watching() {
            self.stop_watching_seek();
        }
        match action {
            Action::None => {}
            Action::Remount => {
                let is_paused = is_paused || now.media == Media::Paused;
                self.free_seek(turn, film, target, is_paused);
            }
            Action::Fail => self.seek_failed(turn, film, target),
        }
    }

    fn free_seek(&mut self, turn: &mut Turn<'_>, film: u64, target: f64, is_paused: bool) {
        let route = self.mount(film).map_or("", |media| media.route_words);
        let line = format!(
            "player: seek did not land; remounting the same plan at the target route={route}"
        );
        self.say(turn, line);
        let step = Step::Begin;
        let flow = FreeSeek {
            film,
            target,
            is_paused,
            step,
        };
        self.enter(turn, Box::new(flow));
    }

    fn seek_failed(&mut self, turn: &mut Turn<'_>, film: u64, target: f64) {
        let media = self.mount(film);
        let route = media.map_or("", |media| media.route_words);
        let is_ffmpeg = media.is_some_and(|media| media.route.use_ffmpeg);
        let line =
            format!("player: seek did not land after the remount; failure recovery route={route}");
        self.say(turn, line);
        if let Some(attempt) = self.attempt.as_mut() {
            attempt.stuck_seek = Some(target);
        }
        self.queue_failure(turn, film, Failed::because(errors::stuck_seek(is_ffmpeg)));
    }

    /// `bale-debug.sh seek-watchdog`
    pub fn describe_seek_watchdog(&self, ms: i64) -> String {
        let Some(dog) = self.attempt.as_ref().map(|attempt| &attempt.seek_watchdog) else {
            return "seek: none remount_spent=False\n".to_owned();
        };
        let spent = capital(dog.remount_spent());
        match (dog.remaining_ms(ms), &self.watched_seek) {
            (Some(left), Some(watched)) => {
                let target = bale_core::playback_stats::labels::trimmed_number(watched.target);
                format!("seek: remaining={left} ms target={target} remount_spent={spent}\n")
            }
            _ => format!("seek: none remount_spent={spent}\n"),
        }
    }
}

/// The same plan, session and tracks once more, at the place of the seek.
struct FreeSeek {
    film: u64,
    target: f64,
    is_paused: bool,
    step: Step,
}

enum Step {
    Begin,
    Mounted,
    Recovered,
    Last,
}

impl Flow for FreeSeek {
    fn who(&self) -> Who {
        Who::FreeingSeek
    }

    fn go(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>, input: Input) -> Next {
        match std::mem::replace(&mut self.step, Step::Last) {
            Step::Begin => {
                let is_sound = flows.mount(self.film).is_some_and(|m| !m.has_failed);
                if !is_sound || !flows.is_current(self.film) {
                    return Next::DONE;
                }
                flows.tell(turn, ControlsNews::HideSkipFeedback);
                flows.pause(turn);
                flows.close_mount(turn);
                flows.set_position(self.target);
                flows.begin_loading(turn);
                let plan = flows.attempt.as_ref().and_then(|a| a.plan());
                let start = plan.map_or(0.0, |plan| timeline::mount_at(plan, self.target));
                self.step = Step::Mounted;
                Next::Call(OpenFilm::at(start, self.is_paused))
            }
            Step::Mounted => match no_failure(input) {
                Ok(_) => Next::DONE,
                Err(trouble) if flows.is_attempt_over() => {
                    show_failure(flows, turn, "seek watchdog remount", &trouble)
                }
                Err(trouble) => {
                    flows.say_trouble(turn, "open", &trouble);
                    self.step = Step::Recovered;
                    Next::Call(Recover::from(Failed::plainly(&trouble)))
                }
            },
            Step::Recovered => match no_failure(input) {
                Ok(_) => Next::DONE,
                Err(trouble) => show_failure(flows, turn, "seek watchdog remount", &trouble),
            },
            Step::Last => Next::DONE,
        }
    }
}
