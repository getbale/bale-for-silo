//! How a film and an attempt end.

use super::order::{Answer, FilmOrder, Number, Order, Place, Question};
use super::pipeline::{Flow, Input, Next, Wait, Who};
use super::world::{ControlsNews, SubtitleCall};
use super::{PlayerFlow, Turn};

/// What the server has to take the last place. The journal keeps the stop if it takes longer, and Back and the suspension
/// don't wait for it.
const STOP_TIME: i64 = 4_000;

impl PlayerFlow {
    /// Pauses the film, whatever is becoming of it.
    pub(super) fn pause(&mut self, turn: &mut Turn<'_>) {
        self.run_film(turn, false);
    }

    /// Closes the film of the attempt. Only the next mount and the visit's end wait until it is gone.
    pub(super) fn close_mount(&mut self, turn: &mut Turn<'_>) {
        turn.world.order(Order::HideVersionNotice);
        let Some(media) = self.attempt.as_mut().and_then(|a| a.media.take()) else {
            return;
        };
        if media.is_mounting {
            (turn.world).order(Order::Film(media.number, FilmOrder::Interrupt));
        }
        // Before its source goes: the last packets then find no decoder for closed captions.
        self.subtitles(turn, SubtitleCall::CloseMount);
        self.close_film(turn, media.number);
    }

    pub(super) fn close_early_film(&mut self, turn: &mut Turn<'_>) {
        if let Some(early) = self.attempt.as_mut().and_then(|a| a.early_film.take()) {
            // Nobody waits until it is gone.
            self.open_films.remove(&early.number);
            (turn.world).order(Order::Film(early.number, FilmOrder::Close));
        }
    }

    /// Nobody hears any more of a film once it was told to close.
    pub(super) fn close_film(&mut self, turn: &mut Turn<'_>, film: u64) {
        self.closing.insert(film);
        self.open_films.remove(&film);
        turn.world.order(Order::Film(film, FilmOrder::Close));
    }

    pub(super) fn new_film(&mut self, turn: &mut Turn<'_>) -> u64 {
        let film = turn.world.new_film();
        self.open_films.insert(film);
        film
    }

    pub(super) fn film_closed(&mut self, mount: u64) {
        self.closing.remove(&mount);
    }

    pub(super) fn place_of(&self, position: f64, is_paused: bool) -> Option<Place> {
        let attempt = self.attempt.as_ref()?;
        Some(Place {
            session: attempt.session.clone()?,
            position: attempt.place_to_report(position),
            is_paused,
        })
    }

    /// The attempt no longer hears what becomes of its session.
    fn stop_watching_session(&mut self, turn: &mut Turn<'_>) {
        if let Some(watch) = self.attempt.as_mut().and_then(|a| a.watch.take()) {
            self.pending.remove(&watch.number);
            self.call_off(turn, watch.number);
        }
    }
}

/// Ends the attempt, whatever it is doing. Nothing that fails on the way holds up the rest.
#[derive(Default)]
pub struct StopAttempt {
    position: f64,
    step: StopStep,
}

#[derive(Default)]
enum StopStep {
    #[default]
    Begin,
    /// Before a server that may take its time.
    DisplayRestored,
    Stopped,
}

impl Flow for StopAttempt {
    fn who(&self) -> Who {
        Who::Stopping
    }

    fn go(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>, _input: Input) -> Next {
        match self.step {
            StopStep::Begin => {
                flows.tell(turn, ControlsNews::HideSkipFeedback);
                flows.subtitles(turn, SubtitleCall::DropLayer { keeps_file: false });
                if flows.attempt.is_some() {
                    flows.pause(turn);
                    self.position = flows.read_position(turn);
                    flows.end_plan(turn);
                    flows.cancel_attempt(turn);
                    flows.close_mount(turn);
                }
                self.step = StopStep::DisplayRestored;
                let restored = flows.ask(turn, Question::RestoreDisplay);
                Next::Wait(Wait::answer(restored))
            }
            StopStep::DisplayRestored => {
                if flows.attempt.is_none() {
                    return Next::DONE;
                }
                flows.say(turn, "player: stop");
                self.step = StopStep::Stopped;
                Next::Call(Box::new(StopSession::at(self.position)))
            }
            StopStep::Stopped => {
                flows.end_attempt(turn);
                Next::DONE
            }
        }
    }
}

impl PlayerFlow {
    /// Nothing the attempt asked for counts any more.
    pub(super) fn cancel_attempt(&mut self, turn: &mut Turn<'_>) {
        let Some(attempt) = self.attempt.as_mut() else {
            return;
        };
        if std::mem::replace(&mut attempt.is_cancelled, true) {
            return;
        }
        let opening = attempt.media.as_mut().filter(|media| media.is_mounting);
        let films = opening
            .map(|media| media.number)
            .into_iter()
            .chain(attempt.early_film.as_ref().map(|early| early.number));
        // They give up what they wait for.
        for film in films.collect::<Vec<_>>() {
            (turn.world).order(Order::Film(film, FilmOrder::Interrupt));
        }
    }

    fn end_attempt(&mut self, turn: &mut Turn<'_>) {
        turn.world.order(Order::TitleChanged);
        if let Some(play) = self.attempt.as_ref().and_then(|a| a.play.as_ref()) {
            turn.world.forget_play(play.number);
        }
        self.close_early_film(turn);
        self.close_mount(turn);
        self.stop_watching_seek();
        if let Some(attempt) = self.attempt.take() {
            turn.world.order(Order::EndAttempt(attempt.number));
        }
        turn.world.order(Order::FreePlaybackMemory);
    }
}

/// The server's last word of a session.
pub struct StopSession {
    position: f64,
    asked: bool,
}

impl StopSession {
    pub fn at(position: f64) -> Self {
        Self {
            position,
            asked: false,
        }
    }
}

impl Flow for StopSession {
    fn who(&self) -> Who {
        Who::Stopping
    }

    fn go(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>, input: Input) -> Next {
        if self.asked {
            match input {
                Input::Answer(Answer::Failed(trouble)) => flows.say_trouble(turn, "stop", &trouble),
                Input::TimedOut => {
                    flows.say_trouble(turn, "stop", &super::errors::Trouble::cancelled());
                }
                _ => {}
            }
            return Next::DONE;
        }
        flows.stop_watching_session(turn);
        let place = flows.place_of(self.position, true);
        let Some(attempt) = flows.attempt.as_mut().filter(|a| a.is_attached) else {
            return Next::DONE;
        };
        attempt.is_attached = false;
        let Some(place) = place.filter(|_| !flows.is_debug_file()) else {
            return Next::DONE;
        };
        self.asked = true;
        let stopped = flows.ask(turn, Question::Stop(place));
        Next::Wait(Wait::answer(stopped).within(turn, STOP_TIME))
    }
}

impl PlayerFlow {
    /// The server made this session for the attempt. From now on it has to be told when that ends.
    pub(super) fn note_session(&mut self, session: Option<String>) {
        if let Some(attempt) = self.attempt.as_mut() {
            attempt.session = session;
            attempt.is_attaching = true;
        }
    }
}

/// Tells the server that the session plays, and hears from then on when it ends it. The place is the attempt's own.
#[derive(Default)]
pub struct AttachSession {
    asked: Option<Number>,
}

impl Flow for AttachSession {
    fn who(&self) -> Who {
        Who::Starting
    }

    fn go(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>, input: Input) -> Next {
        let Some(asked) = self.asked else {
            let position = flows.attempt.as_ref().map_or(0.0, |a| a.position);
            let Some(place) = flows.place_of(position, false) else {
                return Next::DONE;
            };
            let asked = flows.ask(turn, Question::Attach(place));
            self.asked = Some(asked);
            // Also when the visit ends meanwhile: a session that the server made is always stopped.
            return Next::Wait(Wait::answer(asked));
        };
        debug_assert!(asked > 0);
        if let Some(attempt) = flows.attempt.as_mut() {
            attempt.is_attaching = false;
        }
        if let Input::Answer(Answer::Failed(trouble)) = input {
            return Next::End(Err(trouble));
        }
        if let Some(attempt) = flows.attempt.as_mut() {
            attempt.is_attached = true;
        }
        flows.watch_session(turn, true);
        Next::DONE
    }
}
