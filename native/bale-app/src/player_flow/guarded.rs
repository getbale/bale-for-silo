//! The flows with a net under them. When something in them panics, the viewer goes back to the page behind: the film closes, the
//! server gets its stop, and the display and the memory are given back, as at every other end.

use std::panic::{AssertUnwindSafe, catch_unwind};

use super::audio_report::AudioReport;
use super::beside::{Beside, Pending};
use super::leaving::AfterEnd;
use super::order::{Event, FilmOrder, Leave, Order, Question};
use super::pipeline::Pipeline;
use super::quality::Quality;
use super::renewing::Renewals;
use super::skips::Skips;
use super::world::ControlsNews;
use super::{PlayerFlow, Turn};

const FAILED: &str = "This couldn't open";

impl PlayerFlow {
    /// One thing happened: see [`Self::handle`]. What panics ends the visit, and nothing worse.
    pub fn handle_safely(&mut self, turn: &mut Turn<'_>, event: Event) {
        let leave = match event {
            Event::Suspend(leave) => Some(leave),
            _ => None,
        };
        if self.try_it(|flows| flows.handle(turn, event)) {
            return;
        }
        let is_first = self.panics == 1;
        self.try_it(|flows| flows.say(turn, "player: flows failed; closing"));
        let ends = is_first
            && self.try_it(|flows| {
                flows.forget_flows(turn);
                flows.note_leave(turn, leave);
                flows.end_after_a_panic(turn);
                flows.settle(turn);
            });
        if !ends {
            self.end_without_flows(turn);
        }
        if let Some(leave) = leave.filter(|_| !ends) {
            self.try_it(|_| turn.world.order(Order::FinishLeave(leave)));
        }
    }

    fn try_it(&mut self, work: impl FnOnce(&mut Self)) -> bool {
        let is_done = catch_unwind(AssertUnwindSafe(|| work(self))).is_ok();
        self.panics += u32::from(!is_done);
        is_done
    }

    /// Windows waits for this, whether or not the event got as far as to be written down. It may be told twice.
    fn note_leave(&mut self, turn: &mut Turn<'_>, leave: Option<Leave>) {
        if let Some(leave) = leave {
            self.is_suspended = true;
            self.after_end(turn, AfterEnd::FinishLeave(leave));
        }
    }

    /// What was under way may stand anywhere. Nothing of it goes on.
    fn forget_flows(&mut self, turn: &mut Turn<'_>) {
        self.pipeline = Pipeline::default();
        if let Some(number) = self.asked.take() {
            self.call_off(turn, number);
        }
        // A watch may not have been written down for its attempt, and would never end.
        let is_watch = |pending: &Pending| matches!(pending.what, Beside::Watch(_));
        let watches: Vec<_> = (self.pending.iter())
            .filter(|(_, pending)| is_watch(pending))
            .map(|(number, _)| *number)
            .collect();
        for number in watches {
            self.pending.remove(&number);
            self.call_off(turn, number);
        }
        self.later.clear();
        self.skips = Skips::default();
        self.renewals = Renewals::default();
        self.quality = Quality::default();
        self.audio_reports = Vec::<AudioReport>::new();
        (self.watched_seek, self.replacement) = (None, None);
        (self.is_starting, self.is_seeking, self.is_remounting) = (false, false, false);
        if let Some(attempt) = self.attempt.as_mut() {
            // The server has heard of it by now, or will.
            attempt.watch = None;
            attempt.is_attached |= std::mem::take(&mut attempt.is_attaching);
        }
        let attempt = self.attempt.as_ref();
        let kept = attempt.map(|a| (a.media.as_ref().map(|m| m.number), a.early_number()));
        let is_kept = |film: &u64| kept.is_some_and(|(a, b)| a == Some(*film) || b == Some(*film));
        let lost: Vec<_> = (self.open_films.iter().copied())
            .filter(|film| !is_kept(film))
            .collect();
        for film in lost {
            self.close_film(turn, film);
        }
    }

    /// The visit's ordinary end, or the rest of it if it had begun.
    fn end_after_a_panic(&mut self, turn: &mut Turn<'_>) {
        if self.after_end.is_none() {
            return;
        }
        if !self.is_suspended {
            turn.world.order(Order::Toast(FAILED));
        }
        if self.is_active {
            if !self.is_suspended && !self.is_leaving {
                self.tell(turn, ControlsNews::RecordReturn);
            }
            self.end_visit(turn, None);
        } else {
            self.end_visit_again(turn);
        }
        // The app that was left closes the player on its return.
        if !self.is_suspended {
            self.is_leaving = true;
            self.after_end(turn, AfterEnd::GoBack);
        }
    }

    /// The ordinary end panicked too. Each order for itself, by what is known to be left.
    fn end_without_flows(&mut self, turn: &mut Turn<'_>) {
        self.pipeline = Pipeline::default();
        self.later.clear();
        self.pending.clear();
        self.is_active = false;
        let mut orders = vec![Order::RunClock(false)];
        if std::mem::take(&mut self.has_controls) {
            orders.push(Order::CloseControls);
        }
        if std::mem::take(&mut self.is_media_told) {
            orders.push(Order::MediaEnds);
        }
        let films = std::mem::take(&mut self.open_films);
        orders.extend((films.into_iter()).map(|film| Order::Film(film, FilmOrder::Close)));
        orders.push(Order::CloseSubtitles);
        orders.extend(self.last_questions());
        if std::mem::take(&mut self.is_display_active) {
            orders.push(Order::SetDisplayActive(false));
        }
        if std::mem::take(&mut self.has_gc_lease) {
            orders.push(Order::EndGcLease);
        }
        if std::mem::take(&mut self.has_resources) {
            orders.push(Order::EndResources);
        }
        orders.push(Order::ReleaseIdleMemory);
        for after in self.after_end.take().unwrap_or_default() {
            if let AfterEnd::FinishLeave(leave) = after {
                orders.push(Order::FinishLeave(leave));
            }
        }
        if std::mem::take(&mut self.is_on_screen) {
            orders.push(Order::LeaveWindow);
        }
        for order in orders {
            // One that panics must not keep the others.
            self.try_it(|_| turn.world.order(order));
        }
    }

    /// The display's mode and the server's stop. Nobody waits for the answers.
    fn last_questions(&mut self) -> Vec<Order> {
        let place = self.place_of(self.position, true);
        let attempt = self.attempt.take();
        let is_attached = attempt.is_some_and(|a| a.is_attached || a.is_attaching);
        let stop = place.filter(|_| is_attached).map(Question::Stop);
        let questions = [Some(Question::RestoreDisplay), stop];
        let asks = questions.into_iter().flatten().map(|question| {
            let number = self.next_number();
            self.called_off.insert(number);
            Order::Ask(number, Box::new(question))
        });
        asks.collect()
    }
}
