//! Who may stop, open or replace the film, or ask the server for another plan: one flow at a time. A flow is a sequence of
//! steps. Between them it waits for one thing, and any other event may happen meanwhile.
//!
//! A flow can have another one done before it goes on (a mount), or become another one (a recovery): the frames say what
//! is still to be gone on with.

use std::collections::VecDeque;

use super::errors::Trouble;
use super::order::{Answer, Number, Order};
use super::{PlayerFlow, Turn};
use crate::player_face::facts::Media;

/// Who has the pipeline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Who {
    Starting,
    Seeking,
    PlayingOrPausing,
    ChangingTracks,
    ReportingAudio,
    ChangingQuality,
    Recovering,
    Reconnecting,
    /// Mounts the film anew at a seek that didn't land.
    FreeingSeek,
    Stopping,
}

pub type Ended = Result<(), Trouble>;

/// What a step is told.
#[derive(Debug)]
pub enum Input {
    Go,
    Answer(Answer),
    /// What was waited for has come.
    Ready,
    TimedOut,
    /// The attempt or the mount that the wait belonged to was cancelled.
    Cancelled,
    /// The flow that was called has ended.
    Done(Ended),
}

/// What a step has the pipeline do.
pub enum Next {
    Wait(Wait),
    /// This one first. The caller goes on with its end.
    Call(Box<dyn Flow>),
    /// This one in its place.
    Become(Box<dyn Flow>),
    End(Ended),
}

impl Next {
    pub const DONE: Self = Self::End(Ok(()));
}

pub trait Flow: Send {
    fn who(&self) -> Who;
    fn go(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>, input: Input) -> Next;
    /// The pipeline is another flow's by now, or nobody's. Only for the flow that had it.
    fn released(&mut self, _flows: &mut PlayerFlow, _turn: &mut Turn<'_>) {}
}

/// One thing that a flow waits for.
#[derive(Clone, Debug, PartialEq)]
pub struct Wait {
    until: Until,
    /// The time at which it is given up.
    limit: Option<i64>,
    scope: Scope,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Until {
    Answer(Number),
    /// Only the time.
    Time,
    /// The page behind is gone, and so is its memory.
    Room,
    /// Every film that was closed so far is gone.
    Closed,
    ReaderOpened(u64),
    FilmOpened(u64),
    /// The mount can be used, or can't.
    Mounted(u64),
    SeekEnded(u64),
    AudioPicked(u64),
    /// The film does this, or has stopped doing anything.
    Runs(u64, Media),
}

/// Whose end ends the wait.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scope {
    Nothing,
    Attempt,
    Mount(u64),
}

impl Wait {
    pub fn new(until: Until) -> Self {
        Self {
            until,
            limit: None,
            scope: Scope::Nothing,
        }
    }

    pub fn answer(number: Number) -> Self {
        Self::new(Until::Answer(number))
    }

    pub fn pause(turn: &Turn<'_>, ms: i64) -> Self {
        Self::new(Until::Time).within(turn, ms)
    }

    pub fn within(mut self, turn: &Turn<'_>, ms: i64) -> Self {
        self.limit = Some(turn.ms + ms);
        self
    }

    pub fn while_attempt(mut self) -> Self {
        self.scope = Scope::Attempt;
        self
    }

    pub fn while_mount(mut self, mount: u64) -> Self {
        self.scope = Scope::Mount(mount);
        self
    }
}

#[derive(Default)]
pub struct Pipeline {
    who: Option<Who>,
    /// The flow that has it is the first. The last one goes next.
    frames: Vec<Box<dyn Flow>>,
    stands: Stands,
    waiting: VecDeque<Box<dyn Flow>>,
    answer: Option<Answer>,
    is_going: bool,
}

#[derive(Default)]
enum Stands {
    #[default]
    Idle,
    Goes(Input),
    Waits(Wait),
}

impl Pipeline {
    pub fn is_busy(&self) -> bool {
        self.who.is_some()
    }

    #[cfg(test)]
    pub fn who(&self) -> Option<Who> {
        self.who
    }

    /// When the wait is given up.
    pub fn limit(&self) -> Option<i64> {
        match &self.stands {
            Stands::Waits(wait) => wait.limit,
            _ => None,
        }
    }

    /// The flow that has it waits for this answer.
    pub fn waits_for(&self, number: Number) -> bool {
        matches!(&self.stands, Stands::Waits(wait) if wait.until == Until::Answer(number))
    }

    /// Kept until the flow goes on.
    pub fn take_answer(&mut self, answer: Answer) {
        self.answer = Some(answer);
    }

    fn give_to(&mut self, flow: Box<dyn Flow>) {
        self.who = Some(flow.who());
        self.frames = vec![flow];
        self.stands = Stands::Goes(Input::Go);
    }

    /// The next one in the queue has it, or nobody.
    fn release(&mut self) {
        self.who = None;
        self.frames.clear();
        self.stands = Stands::Idle;
        if let Some(next) = self.waiting.pop_front() {
            self.give_to(next);
        }
    }
}

impl PlayerFlow {
    /// The flow begins at once if nobody has the pipeline, else after those that wait already.
    pub(super) fn enter(&mut self, turn: &mut Turn<'_>, flow: Box<dyn Flow>) {
        if self.pipeline.is_busy() {
            // Whoever asks says first what it has to say: the flow that runs hears of nothing before that.
            self.pipeline.waiting.push_back(flow);
            return;
        }
        self.pipeline.give_to(flow);
        self.advance(turn);
    }

    /// Goes on as far as it goes without waiting.
    pub(super) fn advance(&mut self, turn: &mut Turn<'_>) {
        if std::mem::replace(&mut self.pipeline.is_going, true) {
            return;
        }
        while let Some(input) = self.next_input(turn) {
            let Some(mut frame) = self.pipeline.frames.pop() else {
                break;
            };
            match frame.go(self, turn, input) {
                Next::Wait(wait) => {
                    self.pipeline.frames.push(frame);
                    self.pipeline.stands = Stands::Waits(wait);
                }
                Next::Call(called) => {
                    self.pipeline.frames.push(frame);
                    self.pipeline.frames.push(called);
                    self.pipeline.stands = Stands::Goes(Input::Go);
                }
                Next::Become(other) => {
                    self.pipeline.frames.push(other);
                    self.pipeline.stands = Stands::Goes(Input::Go);
                }
                Next::End(ended) if !self.pipeline.frames.is_empty() => {
                    self.pipeline.stands = Stands::Goes(Input::Done(ended));
                }
                Next::End(_) => {
                    self.pipeline.release();
                    frame.released(self, turn);
                }
            }
        }
        self.pipeline.is_going = false;
    }

    fn next_input(&mut self, turn: &mut Turn<'_>) -> Option<Input> {
        match std::mem::take(&mut self.pipeline.stands) {
            Stands::Idle => None,
            Stands::Goes(input) => Some(input),
            Stands::Waits(wait) => {
                let input = self.come(turn, &wait);
                if input.is_none() {
                    self.pipeline.stands = Stands::Waits(wait);
                }
                input
            }
        }
    }

    /// What there is first counts: something that has come is never lost to a limit that ends at the same time.
    fn come(&mut self, turn: &mut Turn<'_>, wait: &Wait) -> Option<Input> {
        if let Some(answer) = self.pipeline.answer.take() {
            return Some(Input::Answer(answer));
        }
        if self.has_come(turn, wait.until) {
            return Some(Input::Ready);
        }
        let is_over = match wait.scope {
            Scope::Nothing => false,
            Scope::Attempt => self.attempt.as_ref().is_none_or(|a| a.is_cancelled),
            Scope::Mount(mount) => self.is_mount_over(mount),
        };
        let input = if is_over {
            Input::Cancelled
        } else if wait.limit.is_some_and(|limit| turn.ms >= limit) {
            Input::TimedOut
        } else {
            return None;
        };
        if let Until::Answer(number) = wait.until {
            self.call_off(turn, number);
        }
        Some(input)
    }

    fn has_come(&self, turn: &Turn<'_>, until: Until) -> bool {
        let mount = |number| self.attempt.as_ref().and_then(|a| a.mount(number));
        match until {
            Until::Answer(_) | Until::Time => false,
            Until::Room => self.room.is_ready(),
            Until::Closed => self.closing.is_empty(),
            Until::ReaderOpened(number) => mount(number).is_some_and(|m| m.reader_opened.is_some()),
            Until::FilmOpened(number) => mount(number).is_some_and(|m| m.film_opened.is_some()),
            Until::Mounted(number) => mount(number).is_some_and(|m| m.is_usable.is_some()),
            Until::SeekEnded(number) => mount(number).is_some_and(|m| m.seek.is_some()),
            Until::AudioPicked(number) => mount(number).is_some_and(|m| m.audio.is_some()),
            Until::Runs(number, wanted) => {
                let runs = turn.world.film(number).media;
                mount(number).is_some()
                    && (runs == wanted || matches!(runs, Media::None | Media::Opening))
            }
        }
    }

    pub(super) fn is_mount_over(&self, number: u64) -> bool {
        let Some(attempt) = self.attempt.as_ref().filter(|a| !a.is_cancelled) else {
            return true;
        };
        attempt.mount(number).is_none_or(|mount| mount.is_cancelled)
    }

    /// Nobody waits for it any more.
    pub(super) fn call_off(&mut self, turn: &mut Turn<'_>, number: Number) {
        self.asked = None;
        self.called_off.insert(number);
        turn.world.order(Order::CallOff(number));
    }
}
