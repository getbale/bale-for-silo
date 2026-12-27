//! What the server hears of one viewer's sessions: where each play is, and where it ended. Everything goes into the
//! journal before it is sent, and one thing is done after the other (reporter_queue.rs), so that the numbers of a
//! session's reports only ever grow (silo-android's SequencedPlayback.kt).

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::Serialize;

use super::connection::{Connection, Patience};
use super::contract::optional_number;
use super::error::SessionError;
use super::journal::{Entry, Journal, Owner, Place, Report, StopReport};
use crate::api::ApiError;
use crate::home_layout::new_id;
use crate::login_source::Renewal;
use crate::playback_calls::session::{self as calls, Receipt, SessionArguments};
use crate::playback_progress as rules;

const EXHAUSTED: SessionError = SessionError::Impossible("Playback sample sequence exhausted.");

pub struct Reporter {
    server: Arc<Connection>,
    journal: Journal,
    owner: Owner,
    /// How long after a report the next one is due.
    interval: Duration,
    /// What the journal holds, once it was read.
    entries: Option<Vec<Entry>>,
    /// The sessions this run of the app attached and hasn't stopped.
    live: HashMap<String, Live>,
}

struct Live {
    place: Place,
    reported: Instant,
}

/// What goes to the server, in the order its fields have always had.
#[derive(Serialize)]
struct Body<'a> {
    installation_id: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    is_paused: Option<bool>,
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "optional_number"
    )]
    position: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sequence: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    stop_id: Option<&'a str>,
}

impl Body<'_> {
    fn of(self, session: &str) -> Result<SessionArguments, SessionError> {
        let body = serde_json::to_string(&self);
        let body = body.map_err(|_| SessionError::Broken("a report is not JSON"))?;
        Ok(SessionArguments::new(session.to_owned(), body))
    }
}

impl Reporter {
    pub fn new(
        server: Arc<Connection>,
        journal: Journal,
        owner: Owner,
        interval: Duration,
    ) -> Self {
        Reporter {
            server,
            journal,
            owner,
            interval,
            entries: None,
            live: HashMap::new(),
        }
    }

    /// Takes on a session the server has just admitted, before anything plays: from here on its stop is certain.
    pub fn attach(&mut self, session: &str, place: Place) -> Result<(), SessionError> {
        check_place(place)?;
        self.server.check()?;
        if self.find(session)?.is_some() {
            let message = "This playback session is already journaled.";
            return Err(SessionError::Impossible(message));
        }
        self.save(Entry {
            owner: self.owner.clone(),
            session_id: session.to_owned(),
            sequence: 0,
            last_position: Some(place),
            progress: None,
            stop: None,
            terminal: false,
        })?;
        let reported = Instant::now();
        self.live
            .insert(session.to_owned(), Live { place, reported });
        Ok(())
    }

    /// Remembers where the play is for the next report. The journal gets it every 10 seconds of film, and at once when
    /// the viewer pauses or goes on.
    pub fn record(&mut self, session: &str, place: Place) -> Result<(), SessionError> {
        check_place(place)?;
        let mut entry = self.active(session)?;
        if let Some(live) = self.live.get_mut(session) {
            live.place = place;
        }
        if rules::should_record_position(saved(&entry), position(place)) {
            entry.last_position = Some(place);
            self.save(entry)?;
        }
        Ok(())
    }

    /// Tells the server now.
    pub fn report(
        &mut self,
        session: &str,
        place: Place,
        patience: &Patience,
    ) -> Result<(), SessionError> {
        check_place(place)?;
        let entry = self.active(session)?;
        if let Some(live) = self.live.get_mut(session) {
            *live = Live {
                place,
                reported: Instant::now(),
            };
        }
        self.progress(entry, place, patience)
    }

    /// Tells the server where the play is if the last report is long enough ago, paused or not. False when it isn't.
    pub fn report_if_due(
        &mut self,
        session: &str,
        patience: &Patience,
    ) -> Result<bool, SessionError> {
        self.server.check()?;
        let Some(live) = self.live.get(session) else {
            return Ok(false);
        };
        let (place, now) = (live.place, Instant::now());
        if !rules::is_report_due(now.duration_since(live.reported), self.interval) {
            return Ok(false);
        }
        let entry = self.active(session)?;
        if let Some(live) = self.live.get_mut(session) {
            live.reported = now;
        }
        self.progress(entry, place, patience)?;
        Ok(true)
    }

    /// The server lost the session: there is nothing to stop, so nothing is sent.
    pub fn abandon(&mut self, session: &str) -> Result<(), SessionError> {
        let entry = self.entry(session)?;
        self.live.remove(session);
        match entry.terminal {
            true => Ok(()),
            false => self.settle(entry),
        }
    }

    /// Ends the session at this place. From here on nothing else is reported of it, also when the server can't be told
    /// now: the journal keeps the stop.
    pub fn stop(
        &mut self,
        session: &str,
        place: Place,
        patience: &Patience,
    ) -> Result<(), SessionError> {
        check_place(place)?;
        let entry = self.entry(session)?;
        self.send_stop(entry, Some(place), rules::stop_attempts(false), patience)
    }

    /// Sends the stops that an earlier run of the app, or a server that couldn't be reached, left. How many it settled.
    pub fn replay(&mut self, patience: &Patience) -> Result<usize, SessionError> {
        self.server.check()?;
        let owner = self.owner.clone();
        let live = self.live.keys().cloned().collect::<Vec<_>>();
        let mut left = self.entries()?.to_vec();
        left.retain(|entry| {
            let is_live = live.contains(&entry.session_id);
            let has_stop = entry.stop.is_some();
            rules::is_replayable_entry(entry.owner == owner, entry.terminal, is_live, has_stop)
        });
        if left.is_empty() {
            return Ok(0);
        }
        // Another installation behind the same address knows nothing of these sessions.
        let ask = self
            .server
            .ask_aside(patience, Renewal::Once, calls::capabilities)?;
        let offer = ask.ok_or(ApiError::Invalid(
            "The server returned no playback capabilities.",
        ))?;
        if offer.installation_id.as_ref() != Some(&owner.installation_id) {
            return Ok(0);
        }
        let count = left.len();
        for entry in left {
            let place = entry.last_position;
            self.send_stop(entry, place, rules::stop_attempts(true), patience)?;
        }
        Ok(count)
    }

    fn progress(
        &mut self,
        mut entry: Entry,
        place: Place,
        patience: &Patience,
    ) -> Result<(), SessionError> {
        // It stays known also when an older report fails again.
        if rules::should_save_last_position(saved(&entry), position(place)) {
            entry.last_position = Some(place);
            self.save(entry.clone())?;
        }
        if let Some(unanswered) = entry.progress.take() {
            entry = self.send_progress(entry, unanswered, patience)?;
        }
        let sequence = rules::next_sequence(entry.sequence).ok_or(EXHAUSTED)?;
        let report = Report {
            installation_id: self.owner.installation_id.clone(),
            sequence,
            position: place.position,
            is_paused: place.is_paused,
        };
        entry.sequence = sequence;
        entry.progress = Some(report.clone());
        self.save(entry.clone())?;
        self.send_progress(entry, report, patience)?;
        Ok(())
    }

    /// The entry as it is once the server took the report.
    fn send_progress(
        &mut self,
        mut entry: Entry,
        report: Report,
        patience: &Patience,
    ) -> Result<Entry, SessionError> {
        let arguments = Body {
            installation_id: &report.installation_id,
            is_paused: Some(report.is_paused),
            position: Some(report.position),
            sequence: Some(report.sequence),
            stop_id: None,
        }
        .of(&entry.session_id)?;
        let post = move |api: crate::api::Api| calls::progress(api, &arguments);
        let receipt = self.server.ask_aside(patience, Renewal::Once, post)?;
        let receipt = receipt.ok_or(ApiError::Invalid(
            "The server returned no playback progress receipt.",
        ))?;
        entry.sequence = accepted(&report, entry.sequence, &receipt).ok_or(ApiError::Invalid(
            "Playback returned an inconsistent progress receipt.",
        ))?;
        entry.progress = None;
        self.save(entry.clone())?;
        Ok(entry)
    }

    fn send_stop(
        &mut self,
        mut entry: Entry,
        place: Option<Place>,
        attempts: i32,
        patience: &Patience,
    ) -> Result<(), SessionError> {
        self.server.check()?;
        let at = place.map(|place| place.position);
        let plan = rules::plan_stop(entry.terminal, entry.stop.is_some(), entry.sequence, at);
        match plan.status {
            rules::StopPlanStatus::AlreadyTerminal => return Ok(()),
            rules::StopPlanStatus::InvalidPosition => return Err(SessionError::Position),
            rules::StopPlanStatus::SequenceExhausted => return Err(EXHAUSTED),
            rules::StopPlanStatus::ReuseExistingStop => {}
            rules::StopPlanStatus::CreateStop => {
                entry.stop = Some(StopReport {
                    installation_id: self.owner.installation_id.clone(),
                    stop_id: new_id(),
                    sequence: plan.stop_sequence,
                    position: at,
                    is_paused: place.map(|place| place.is_paused),
                });
                entry.sequence = plan.entry_sequence;
                entry.last_position = place;
                self.save(entry.clone())?;
            }
        }
        self.live.remove(&entry.session_id);
        let Some(stop) = entry.stop.clone() else {
            return Ok(());
        };
        for attempt in 0..attempts {
            let error = match self.post_stop(&entry.session_id, &stop, patience) {
                Ok(()) => return self.settle(entry),
                Err(error) => error,
            };
            let (kind, status) = match &error {
                SessionError::Api(ApiError::NoAnswer(_)) => (rules::StopErrorKind::HttpRequest, 0),
                SessionError::Api(ApiError::Refused(refusal)) if !refusal.unreadable => {
                    (rules::StopErrorKind::Api, i32::from(refusal.status))
                }
                _ => (rules::StopErrorKind::Other, 0),
            };
            let decision = rules::stop_error_decision(kind, status, attempt, attempts);
            match decision.action {
                // The server knows no such session: there is nothing left to stop.
                rules::StopErrorAction::SettleTerminal => return self.settle(entry),
                rules::StopErrorAction::Rethrow => return Err(error),
                rules::StopErrorAction::RetryAfterDelay => {
                    let delay = Duration::from_millis(decision.delay_ms.unsigned_abs().into());
                    if !patience.stop.wait(delay) {
                        return Err(SessionError::STOPPED);
                    }
                }
            }
        }
        Ok(())
    }

    fn post_stop(
        &self,
        session: &str,
        stop: &StopReport,
        patience: &Patience,
    ) -> Result<(), SessionError> {
        let arguments = Body {
            installation_id: &stop.installation_id,
            is_paused: stop.is_paused,
            position: stop.position,
            sequence: stop.sequence,
            stop_id: Some(&stop.stop_id),
        }
        .of(session)?;
        let post = move |api: crate::api::Api| calls::stop(api, &arguments);
        let receipt = self.server.ask_aside(patience, Renewal::Never, post)?;
        let receipt = receipt.ok_or(ApiError::Invalid(
            "The server returned no playback stop receipt.",
        ))?;
        let outcome = match receipt.outcome.as_deref() {
            Some("replayed") => rules::StopOutcome::Replayed,
            Some("stopped") => rules::StopOutcome::Stopped,
            _ => rules::StopOutcome::Other,
        };
        let is_this_stop = receipt.stop_id.as_deref() == Some(&stop.stop_id);
        match rules::validate_stop_receipt(outcome, is_this_stop) {
            true => Ok(()),
            false => {
                let message = "The playback stop receipt did not match the request.";
                Err(ApiError::Invalid(message).into())
            }
        }
    }

    fn settle(&mut self, mut entry: Entry) -> Result<(), SessionError> {
        entry.terminal = true;
        entry.progress = None;
        self.save(entry)
    }

    fn entries(&mut self) -> Result<&[Entry], SessionError> {
        if self.entries.is_none() {
            self.entries = Some(self.journal.read()?);
        }
        Ok(self.entries.as_deref().unwrap_or_default())
    }

    fn find(&mut self, session: &str) -> Result<Option<Entry>, SessionError> {
        let owner = self.owner.clone();
        let mut entries = self.entries()?.iter();
        let found = entries.find(|entry| entry.owner == owner && entry.session_id == session);
        Ok(found.cloned())
    }

    fn entry(&mut self, session: &str) -> Result<Entry, SessionError> {
        self.server.check()?;
        let message = "This playback session has no journal authority.";
        self.find(session)?.ok_or(SessionError::Impossible(message))
    }

    /// The entry of a session that still plays.
    fn active(&mut self, session: &str) -> Result<Entry, SessionError> {
        let entry = self.entry(session)?;
        let is_live = self.live.contains_key(session);
        match rules::is_active_entry(is_live, entry.terminal, entry.stop.is_some()) {
            true => Ok(entry),
            false => {
                let message = "Playback is stopping or no longer active.";
                Err(SessionError::Impossible(message))
            }
        }
    }

    /// Puts the entry last, where its older self goes. Of what is settled only the newest few stay.
    fn save(&mut self, entry: Entry) -> Result<(), SessionError> {
        self.server.check()?;
        let owner = self.owner.clone();
        let is_own = entry.owner == owner;
        let entries = self.entries()?;
        let known = entries
            .iter()
            .map(|old| rules::JournalSaveEntry {
                same_key_as_new: old.owner == entry.owner && old.session_id == entry.session_id,
                is_current_owner: old.owner == owner,
                is_terminal: old.terminal,
            })
            .collect::<Vec<_>>();
        let keep = rules::plan_journal_save(&known, is_own, entry.terminal);
        let mut next = entries
            .iter()
            .zip(keep)
            .filter(|(_, keep)| *keep)
            .map(|(old, _)| old.clone())
            .collect::<Vec<_>>();
        next.push(entry);
        self.journal.write(&next)?;
        self.entries = Some(next);
        self.server.check()
    }
}

fn check_place(place: Place) -> Result<(), SessionError> {
    match rules::is_valid_position(place.position) {
        true => Ok(()),
        false => Err(SessionError::Position),
    }
}

fn position(place: Place) -> rules::Position {
    rules::Position {
        position: place.position,
        is_paused: place.is_paused,
    }
}

fn saved(entry: &Entry) -> Option<rules::Position> {
    entry.last_position.map(position)
}

/// The number the session's reports go on from.
fn accepted(report: &Report, sequence: i64, receipt: &Receipt) -> Option<i64> {
    let accepted = receipt.accepted.as_ref();
    rules::apply_progress_receipt(rules::ProgressReceiptInput {
        outcome: match receipt.outcome.as_deref() {
            Some("applied") => rules::ProgressOutcome::Applied,
            Some("replayed") => rules::ProgressOutcome::Replayed,
            Some("stale_sample") => rules::ProgressOutcome::StaleSample,
            _ => rules::ProgressOutcome::Other,
        },
        sent_sequence: report.sequence,
        sent_position: report.position,
        sent_is_paused: report.is_paused,
        entry_sequence: sequence,
        accepted_sequence: accepted.and_then(|accepted| accepted.sequence),
        accepted_position: accepted.and_then(|accepted| accepted.position),
        accepted_is_paused: accepted.and_then(|accepted| accepted.is_paused),
    })
}
