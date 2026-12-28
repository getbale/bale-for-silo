//! What goes on beside the pipeline: answers that no flow waits for, and what is looked at again after a while.

use bale_core::track_preferences::PlayerTrackKind;

use super::errors::Trouble;
use super::order::{Answer, Number, Order, Place, Question};
use super::renewing::Loss;
use super::{PlayerFlow, Turn};

/// What an answer is for that no flow waits for.
#[derive(Debug)]
pub struct Pending {
    pub what: Beside,
    /// When it is given up.
    limit: Option<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Beside {
    Room,
    /// The subtitles' look for this attempt.
    Look(u64),
    /// Whether the session of this attempt goes on.
    Watch(u64),
    /// The place that the server hears of this attempt.
    Post(u64),
    Summary,
    TrackSave(PlayerTrackKind),
    /// The journal forgets a lost session before the next start.
    Abandon,
    /// A session that came too late.
    LateAttach,
    LateStop,
}

/// What the journal gives the server for a session that nobody plays.
const LATE_STOP_TIME: i64 = 4_000;

impl PlayerFlow {
    /// Asks beside the pipeline.
    pub(super) fn ask_beside(
        &mut self,
        turn: &mut Turn<'_>,
        question: Question,
        what: Beside,
    ) -> Number {
        self.ask_beside_within(turn, question, what, None)
    }

    pub(super) fn ask_beside_within(
        &mut self,
        turn: &mut Turn<'_>,
        question: Question,
        what: Beside,
        time: Option<i64>,
    ) -> Number {
        let number = self.next_number();
        let limit = time.map(|time| turn.ms + time);
        self.pending.insert(number, Pending { what, limit });
        turn.world.order(Order::Ask(number, Box::new(question)));
        number
    }

    /// Nothing of this kind is waited for any more.
    pub(super) fn forget_beside(&mut self, what: Beside) {
        self.pending.retain(|_, pending| pending.what != what);
    }

    /// A place is on its way to the server.
    pub(super) fn is_posting(&self) -> bool {
        let mut pending = self.pending.values();
        pending.any(|pending| matches!(pending.what, Beside::Post(_)))
    }

    pub(super) fn hear_answer(&mut self, turn: &mut Turn<'_>, number: Number, answer: Answer) {
        if self.pipeline.waits_for(number) {
            self.asked = None;
            self.pipeline.take_answer(answer);
        } else if let Some(pending) = self.pending.remove(&number) {
            self.hear_beside(turn, pending.what, answer);
        } else if self.called_off.remove(&number) {
            self.hear_too_late(turn, answer);
        }
    }

    fn hear_beside(&mut self, turn: &mut Turn<'_>, what: Beside, answer: Answer) {
        match (what, answer) {
            (Beside::Room, answer) => self.room_answered(turn, answer),
            (Beside::Look(attempt), answer) => self.look_was_read(turn, attempt, &answer),
            (Beside::Watch(attempt), answer) => self.session_is_over(turn, attempt, answer),
            (Beside::Post(attempt), Answer::Failed(trouble)) => {
                self.post_failed(turn, attempt, trouble);
            }
            (Beside::Summary, Answer::Is(false)) => {
                self.say(turn, "player: plan summary not accepted");
            }
            (Beside::Summary, Answer::Failed(trouble)) => {
                self.say_trouble(turn, "plan summary", &trouble);
            }
            (Beside::TrackSave(kind), answer) => self.track_was_saved(turn, kind, answer),
            (Beside::Abandon, answer) => self.session_was_abandoned(turn, answer),
            (Beside::Post(_) | Beside::Summary | Beside::LateAttach | Beside::LateStop, _) => {}
        }
    }

    /// Only the session of a start counts that the viewer left meanwhile: it is told that it has ended.
    fn hear_too_late(&mut self, turn: &mut Turn<'_>, answer: Answer) {
        let Answer::Started(started) = answer else {
            return;
        };
        let is_playable = super::adoption::check_playable(&started.decision).is_ok();
        let Some(session) = started.decision.session_id.filter(|_| is_playable) else {
            return;
        };
        let place = Place {
            session,
            position: 0.0,
            is_paused: true,
        };
        self.ask_beside(turn, Question::Attach(place.clone()), Beside::LateAttach);
        let limit = Some(LATE_STOP_TIME);
        self.ask_beside_within(turn, Question::Stop(place), Beside::LateStop, limit);
    }

    /// Does what the time has come for.
    pub(super) fn wake_beside(&mut self, turn: &mut Turn<'_>) {
        let is_late = |pending: &Pending| pending.limit.is_some_and(|limit| turn.ms >= limit);
        let mut late: Vec<_> = (self.pending.iter())
            .filter(|(_, pending)| is_late(pending))
            .map(|(number, _)| *number)
            .collect();
        late.sort_unstable();
        for number in late {
            turn.world.order(Order::CallOff(number));
            if let Some(pending) = self.pending.remove(&number) {
                self.hear_beside(turn, pending.what, Answer::Failed(Trouble::cancelled()));
            }
        }
        self.look_at_audio_reports(turn);
        self.look_at_renewal(turn);
    }

    pub(super) fn next_wake_beside(&self) -> impl Iterator<Item = i64> {
        let limits = self.pending.values().filter_map(|pending| pending.limit);
        let reports = self.audio_reports.iter().map(|report| report.looks_at);
        limits.chain(reports).chain(self.renewals.looks_at())
    }

    fn post_failed(&mut self, turn: &mut Turn<'_>, attempt: u64, trouble: Trouble) {
        if trouble.is_cancelled || self.left_for_server_end(turn, attempt, &trouble) {
            return;
        }
        if !self.renewed_lost_session(turn, attempt, &trouble, Loss::Progress) {
            self.say_trouble(turn, "progress flush", &trouble);
        }
    }

    /// Tells the server the place at once, beside the film: the next key must not wait for the answer.
    pub(super) fn post_position(&mut self, turn: &mut Turn<'_>, position: f64, is_paused: bool) {
        // The visit's end tells the last place itself.
        if !self.is_active || self.is_debug_file() {
            return;
        }
        if let (Some(place), Some(attempt)) =
            (self.place_of(position, is_paused), self.attempt_number())
        {
            self.ask_beside(turn, Question::Post(place), Beside::Post(attempt));
        }
    }

    pub(super) fn attempt_number(&self) -> Option<u64> {
        self.attempt.as_ref().map(|attempt| attempt.number)
    }

    fn track_was_saved(&mut self, turn: &mut Turn<'_>, kind: PlayerTrackKind, answer: Answer) {
        let kind = super::tracks::word(kind);
        match answer {
            Answer::Failed(trouble) => {
                self.say_trouble(turn, &format!("{kind} preference"), &trouble);
            }
            _ => self.say(turn, format!("player: {kind} preference saved")),
        }
    }
}
