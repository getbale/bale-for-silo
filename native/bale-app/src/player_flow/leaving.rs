//! The end of a visit, however it comes: Back, the next episode, another page, or the viewer leaves the app.

use super::closing::StopAttempt;
use super::opening::CLOSE_TIME;
use super::order::{Leave, Number, Order, Question};
use super::pipeline::{Flow, Input, Next, Until, Wait, Who};
use super::world::{ControlsNews, SubtitleCall};
use super::{PlayerFlow, Turn};
use crate::player_face::request::{NextPlay, Request};

/// What waits until the visit has ended.
pub enum AfterEnd {
    GoBack,
    /// Windows waits for it before it suspends the app.
    FinishLeave(Leave),
    /// The viewer came back into the app meanwhile.
    GoBackAfterReturn,
    OpenNext(Box<NextPlay>, Option<Number>),
    /// The debug server waits, to open something else.
    #[cfg(any(test, feature = "debug-probes"))]
    Reply(Number),
}

impl PlayerFlow {
    /// What is open over the film closes first, then the player.
    pub(super) fn back(&mut self, turn: &mut Turn<'_>) {
        // Once the player is leaving there is nothing left to close.
        if self.is_leaving {
            self.go_back_instead(turn);
        } else if !self.tell(turn, ControlsNews::Back) {
            self.leave(turn);
        }
    }

    /// This episode closes for the next one, and can't play on any more: the player closes in its place, as when the episode
    /// has ended (PL-11). What the close is at goes on.
    fn go_back_instead(&mut self, turn: &mut Turn<'_>) {
        for after in self.after_end.iter_mut().flatten() {
            let AfterEnd::OpenNext(next, head_start) = after else {
                continue;
            };
            let (played, head_start) = (next.played.take(), head_start.take());
            *after = AfterEnd::GoBack;
            let line = "player: up next stopped while the episode closed";
            turn.world.order(Order::Log(line.into()));
            Self::call_off_next(turn, head_start);
            turn.world
                .order(Order::Controls(Request::RecordReturn(played)));
        }
    }

    pub(super) fn leave(&mut self, turn: &mut Turn<'_>) {
        if std::mem::replace(&mut self.is_leaving, true) {
            return;
        }
        self.tell(turn, ControlsNews::RecordReturn);
        self.end_visit(turn, Some(AfterEnd::GoBack));
    }

    /// Leaving the app ends the viewing (behavior-spec PL-8).
    pub(super) fn suspend(&mut self, turn: &mut Turn<'_>, leave: Leave) {
        if leave == Leave::Suspended {
            self.say(turn, "player: suspending");
        }
        self.is_in_background = true;
        // What was played is known only until the session has stopped.
        if !self.is_suspended && !self.is_leaving {
            self.tell(turn, ControlsNews::RecordReturn);
        }
        self.is_suspended = true;
        self.end_visit(turn, Some(AfterEnd::FinishLeave(leave)));
    }

    /// The viewer is back in the app: the player closes to the page it was opened from, as on Apple TV and Android TV.
    pub(super) fn resume(&mut self, turn: &mut Turn<'_>, is_in_background: bool) {
        self.is_in_background = is_in_background;
        if self.is_suspended {
            self.after_end(turn, AfterEnd::GoBackAfterReturn);
        }
    }

    /// Something else takes the screen from now on.
    pub(super) fn leave_screen(&mut self, turn: &mut Turn<'_>) {
        self.is_on_screen = false;
        self.end_visit(turn, None);
    }

    /// A fresh player for the next episode replaces this one, and has the same way back.
    pub(super) fn play_next(&mut self, turn: &mut Turn<'_>, next: NextPlay) {
        // The viewer left the app meanwhile: nothing plays by itself on a return (PL-8).
        if self.is_suspended {
            return;
        }
        self.is_leaving = true;
        let head_start = self.next_head_start.take();
        let next = AfterEnd::OpenNext(Box::new(next), head_start);
        self.end_visit(turn, Some(next));
    }

    /// The end that had begun didn't get through. What it has done isn't done twice.
    pub(super) fn end_visit_again(&mut self, turn: &mut Turn<'_>) {
        self.stop_at_once(turn);
        self.enter(turn, Box::new(EndVisit::default()));
    }

    /// Everything stops now, and what takes a while once the flow that runs lets go.
    pub(super) fn end_visit(&mut self, turn: &mut Turn<'_>, after: Option<AfterEnd>) {
        if std::mem::replace(&mut self.is_active, false) {
            self.stop_at_once(turn);
            self.enter(turn, Box::new(EndVisit::default()));
        }
        if let Some(after) = after {
            self.after_end(turn, after);
        }
    }

    pub(super) fn after_end(&mut self, turn: &mut Turn<'_>, after: AfterEnd) {
        match self.after_end.as_mut() {
            Some(waiting) => waiting.push(after),
            None => self.go_on_after_end(turn, after),
        }
    }

    fn stop_at_once(&mut self, turn: &mut Turn<'_>) {
        if self.has_error {
            turn.world.order(Order::HideError);
        }
        if std::mem::replace(&mut self.has_controls, false) {
            turn.world.order(Order::CloseControls);
        }
        if std::mem::replace(&mut self.is_media_told, false) {
            turn.world.order(Order::MediaEnds);
        }
        self.end_head_start(turn);
        let of_next = self.next_head_start.take();
        Self::call_off_next(turn, of_next);
        self.cancel_attempt(turn);
        if self.attempt.is_some() {
            self.pause(turn);
            self.read_position(turn);
        }
        turn.world.order(Order::RunClock(false));
        // Not once the pipeline is free: what draws them has to go before the app is suspended.
        self.subtitles(turn, SubtitleCall::DropLayer { keeps_file: false });
        self.set_loading(turn, false);
    }

    fn go_on_after_end(&mut self, turn: &mut Turn<'_>, after: AfterEnd) {
        match after {
            AfterEnd::GoBack => self.leave_window(turn),
            AfterEnd::FinishLeave(leave) => turn.world.order(Order::FinishLeave(leave)),
            AfterEnd::GoBackAfterReturn => {
                if !self.is_leaving && !self.is_in_background && self.is_on_screen {
                    self.is_leaving = true;
                    self.say(turn, "player: closed after the app was left");
                    self.leave_window(turn);
                }
            }
            AfterEnd::OpenNext(next, head_start) if self.is_on_screen => {
                self.is_on_screen = false;
                turn.world.order(Order::OpenNext(next, head_start));
            }
            AfterEnd::OpenNext(_, head_start) => Self::call_off_next(turn, head_start),
            #[cfg(any(test, feature = "debug-probes"))]
            AfterEnd::Reply(number) => self.reply(number, super::playback_control::OK, ""),
        }
    }

    /// No player comes that would take it.
    pub(super) fn call_off_next(turn: &mut Turn<'_>, head_start: Option<Number>) {
        if let Some(number) = head_start {
            turn.world.order(Order::CallOff(number));
        }
    }

    /// The page behind comes back, unless something else has the screen already.
    pub(super) fn leave_window(&mut self, turn: &mut Turn<'_>) {
        if std::mem::replace(&mut self.is_on_screen, false) {
            turn.world.order(Order::LeaveWindow);
        }
    }

    fn give_back_resources(&mut self, turn: &mut Turn<'_>) {
        if std::mem::replace(&mut self.has_resources, false) {
            turn.world.order(Order::EndResources);
        }
        turn.world.order(Order::ReleaseIdleMemory);
    }
}

#[derive(Default)]
struct EndVisit {
    step: EndStep,
}

#[derive(Default)]
enum EndStep {
    #[default]
    Begin,
    Stopped,
    DisplayRestored,
    FilmClosed,
}

impl Flow for EndVisit {
    fn who(&self) -> Who {
        Who::Stopping
    }

    fn go(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>, input: Input) -> Next {
        match self.step {
            EndStep::Begin => {
                self.step = EndStep::Stopped;
                Next::Call(Box::new(StopAttempt::default()))
            }
            EndStep::Stopped => {
                turn.world.order(Order::CloseSubtitles);
                self.step = EndStep::DisplayRestored;
                Next::Wait(Wait::answer(flows.ask(turn, Question::RestoreDisplay)))
            }
            EndStep::DisplayRestored => {
                flows.set_display_active(turn, false);
                // What is idle can only go once the film has let go of it.
                self.step = EndStep::FilmClosed;
                Next::Wait(Wait::new(Until::Closed).within(turn, CLOSE_TIME))
            }
            EndStep::FilmClosed => {
                flows.note_slow_close(turn, &input, "shutdown");
                flows.give_back_resources(turn);
                Next::DONE
            }
        }
    }

    fn released(&mut self, flows: &mut PlayerFlow, turn: &mut Turn<'_>) {
        for after in flows.after_end.take().unwrap_or_default() {
            flows.go_on_after_end(turn, after);
        }
    }
}
