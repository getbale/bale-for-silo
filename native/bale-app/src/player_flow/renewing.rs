//! A session that the server lost or ended. A lost one gets a successor at the same place, once in a while; an ended one ends the
//! visit.

use bale_core::playback_stats::labels::trimmed_number;
use bale_core::player_session::ended::ServerEnd;
use bale_core::title_choice::Launch;

use super::attempt::Watch;
use super::beside::Beside;
use super::errors::Trouble;
use super::order::{Answer, Order, Question};
use super::request::PlayRequest;
use super::{Later, PlayerFlow, Turn, capital};

/// A session that is lost again so soon isn't renewed: a server that keeps forgetting them ends in the ordinary failure.
const QUIET_TIME: i64 = 120_000;
/// How often a renewal looks whether the start before it is through.
const LOOKS_EVERY: i64 = 50;

/// What found the loss.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Loss {
    Progress,
    Replan,
}

#[derive(Default)]
pub struct Renewals {
    renewed_at: Option<i64>,
    /// The attempt whose session was lost, and by what it was found.
    lost: Option<(u64, Loss)>,
    looks_at: Option<i64>,
    /// The start that follows once the journal has forgotten the lost session.
    next: Option<PlayRequest>,
}

impl Renewals {
    pub fn looks_at(&self) -> Option<i64> {
        self.looks_at
    }

    pub fn reset(&mut self) {
        self.renewed_at = None;
    }

    fn may_renew(&mut self, now: i64) -> bool {
        if self.renewed_at.is_some_and(|at| now - at < QUIET_TIME) {
            return false;
        }
        self.renewed_at = Some(now);
        true
    }
}

impl PlayerFlow {
    /// True: the session was lost and is renewed, so that whoever found it out starts nothing else.
    pub(super) fn renewed_lost_session(
        &mut self,
        turn: &mut Turn<'_>,
        attempt: u64,
        trouble: &Trouble,
        loss: Loss,
    ) -> bool {
        trouble.is_lost() && self.renew_session(turn, attempt, loss)
    }

    fn renew_session(&mut self, turn: &mut Turn<'_>, attempt: u64, loss: Loss) -> bool {
        if !self.is_here() || self.attempt_number() != Some(attempt) {
            return false;
        }
        // Another request found it before.
        if self.attempt.as_ref().is_some_and(|a| a.is_renewing) {
            return true;
        }
        if !self.renewals.may_renew(turn.ms) {
            let line = format!(
                "player: session lost again right after a renewal source={loss:?}; not renewing"
            );
            self.say(turn, line);
            return false;
        }
        if let Some(attempt) = self.attempt.as_mut() {
            attempt.is_renewing = true;
        }
        self.renewals.lost = Some((attempt, loss));
        // What found the loss is done first.
        self.later.push_back(Later::RenewSession);
        true
    }

    pub(super) fn look_at_renewal(&mut self, turn: &mut Turn<'_>) {
        if self.renewals.looks_at.is_some_and(|at| turn.ms >= at) {
            self.renewals.looks_at = None;
            self.go_on_renewing(turn);
        }
    }

    pub(super) fn go_on_renewing(&mut self, turn: &mut Turn<'_>) {
        let Some((lost, loss)) = self.renewals.lost else {
            return;
        };
        if self.is_starting && self.is_active && !self.is_leaving {
            self.renewals.looks_at = Some(turn.ms + LOOKS_EVERY);
            return;
        }
        self.renewals.lost = None;
        if !self.is_here() || self.attempt_number() != Some(lost) {
            return;
        }
        let position = self.read_position(turn);
        let is_paused = self.is_paused(turn);
        let source = match loss {
            Loss::Progress => "progress",
            Loss::Replan => "replan",
        };
        let (place, paused) = (trimmed_number(position), capital(is_paused));
        let line =
            format!("player: session lost source={source}; renewing at {place} paused={paused}");
        self.say(turn, line);
        let Some(attempt) = self.attempt.as_mut() else {
            return;
        };
        self.renewals.next = Some(attempt.successor(position, is_paused));
        // The server has nothing to stop: a session that isn't attached gets no stop.
        let session = attempt.session.clone().filter(|_| attempt.is_attached);
        attempt.is_attached = false;
        match session {
            Some(session) => {
                self.ask_beside(turn, Question::Abandon(session), Beside::Abandon);
            }
            None => self.start_renewed(turn),
        }
    }

    pub(super) fn session_was_abandoned(&mut self, turn: &mut Turn<'_>, answer: Answer) {
        if let Answer::Failed(trouble) = answer {
            self.say_trouble(turn, "lost session journal", &trouble);
        }
        self.start_renewed(turn);
    }

    fn start_renewed(&mut self, turn: &mut Turn<'_>) {
        if let Some(request) = self.renewals.next.take().filter(|_| self.is_here()) {
            self.request = request;
            self.start(turn);
        }
    }

    /// Hears from now on when the server ends or loses the session. `renews`: a lost one is worth an answer.
    pub(super) fn watch_session(&mut self, turn: &mut Turn<'_>, renews: bool) {
        let Some(attempt) = self.attempt.as_ref() else {
            return;
        };
        let (number, session) = (attempt.number, attempt.session.clone());
        let Some(session) = session else {
            return;
        };
        let question = Question::Watch { session, renews };
        let asked = self.ask_beside(turn, question, Beside::Watch(number));
        if let Some(attempt) = self.attempt.as_mut() {
            attempt.watch = Some(Watch {
                number: asked,
                renews,
            });
        }
    }

    pub(super) fn session_is_over(&mut self, turn: &mut Turn<'_>, attempt: u64, answer: Answer) {
        let current = self.attempt.as_mut().filter(|a| a.number == attempt);
        let Some(watch) = current.and_then(|attempt| attempt.watch.take()) else {
            return;
        };
        match answer {
            Answer::SessionOver(Some(end)) => self.leave_server_ended(turn, attempt, end),
            // One that isn't renewed is watched on, for a failure or the server's end.
            Answer::SessionOver(None) if watch.renews => {
                if !self.renew_session(turn, attempt, Loss::Progress) {
                    self.watch_session(turn, false);
                }
            }
            Answer::Failed(trouble) => self.say_trouble(turn, "reporter", &trouble),
            _ => {}
        }
    }

    /// True: the server ended the session, and the player leaves with its notice.
    pub(super) fn left_for_server_end(
        &mut self,
        turn: &mut Turn<'_>,
        attempt: u64,
        trouble: &Trouble,
    ) -> bool {
        let Some(end) = trouble.server_end() else {
            return false;
        };
        self.leave_server_ended(turn, attempt, end);
        true
    }

    fn leave_server_ended(&mut self, turn: &mut Turn<'_>, attempt: u64, end: ServerEnd) {
        if !self.is_active || self.is_leaving || self.attempt_number() != Some(attempt) {
            return;
        }
        let reason = end.name();
        let line = format!("player: server ended the session reason={reason}; leaving");
        self.say(turn, line);
        turn.world.order(Order::Toast(notice(end)));
        self.leave(turn);
    }
}

impl super::attempt::Attempt {
    /// The same file and tracks where the film is now. Without a picture so far there is no place to go on from: the start is
    /// made again as it was.
    fn successor(&self, position: f64, is_paused: bool) -> PlayRequest {
        let tracks = self.plan().and_then(|plan| plan.selected_tracks.as_ref());
        let index = |track: Option<i64>| track.and_then(|at| i32::try_from(at).ok());
        let audio = index(tracks.and_then(|t| t.audio.as_ref()?.index)).filter(|at| *at >= 0);
        let subtitle = index(tracks.and_then(|t| t.subtitle.as_ref()?.index));
        let source = self.plan().and_then(|plan| plan.source.as_ref());
        let file = source.and_then(|source| source.media_file_id.clone());
        let original = &self.request.launch;
        let launch = Launch {
            file_id: (file.or_else(|| self.file.clone())).or_else(|| original.file_id.clone()),
            audio_index: audio.or(original.audio_index),
            subtitle_index: Some(subtitle.unwrap_or(-1).max(-1)),
            ..original.clone()
        };
        let request = PlayRequest {
            launch,
            starts_paused: is_paused,
            ..self.request.clone()
        };
        if !self.has_played {
            return request;
        }
        PlayRequest {
            place: Some(position),
            keeps_place: true,
            ..request
        }
    }
}

fn notice(end: ServerEnd) -> &'static str {
    match end {
        ServerEnd::Administrator => "An administrator ended this playback session.",
        ServerEnd::NoProgress => "Playback stopped because it stalled for too long.",
        ServerEnd::Unspecified => "This playback session ended. Start playing again.",
        ServerEnd::PausedTimeout => "Playback stopped because it was paused for too long.",
    }
}
