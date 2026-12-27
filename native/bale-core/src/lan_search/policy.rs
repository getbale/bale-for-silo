//! When the network is browsed, who is asked, and what becomes of the answers. It does nothing itself and has no clock: it
//! is told what happened and when, and says what to do.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use super::rules::{self, Health};
use super::{Device, FoundServer, Heard};

const REFRESH: Duration = Duration::from_secs(30);
/// Once, after the first time that browsing fails.
const QUICK_RETRY: Duration = Duration::from_secs(2);
/// Before a server that isn't listed yet is asked the second time.
const SECOND_ATTEMPT: Duration = Duration::from_secs(3);
/// So many are asked at the same time.
const SLOTS: usize = 4;

/// What to do now, in this order.
#[derive(Debug, PartialEq)]
pub enum Step {
    Browse,
    StopBrowsing,
    /// [`Policy::answered`] tells what came of it, in any case.
    Ask(Candidate),
    /// Nobody needs this answer any more.
    Drop(u64),
    Publish(Vec<FoundServer>),
    Note(String),
}

/// A server that announced itself.
#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    pub ticket: u64,
    /// The identity it is to have.
    pub id: String,
    /// What the announcement calls it.
    pub name: String,
    pub origins: Vec<String>,
}

struct Entry {
    key: String,
    candidate: Candidate,
    health: Health,
    asks: Asks,
    attempts_left: u8,
}

#[derive(Clone, Copy, PartialEq)]
enum Asks {
    /// Until the next refresh.
    Nothing,
    /// It waits for its turn.
    Waits,
    IsAsked,
    AgainAt(Instant),
}

pub struct Policy {
    entries: Vec<Entry>,
    /// The tickets of the entries that wait for their turn.
    waiting: VecDeque<u64>,
    /// Also those that are dropped and still on their way.
    asked: usize,
    last_ticket: u64,
    refreshes_at: Instant,
    retries_at: Option<Instant>,
    has_failed: bool,
    has_retried: bool,
    steps: Vec<Step>,
}

impl Policy {
    pub fn new(now: Instant) -> Self {
        Policy {
            entries: Vec::new(),
            waiting: VecDeque::new(),
            asked: 0,
            last_ticket: 0,
            refreshes_at: now + REFRESH,
            retries_at: None,
            has_failed: false,
            has_retried: false,
            steps: vec![Step::Browse],
        }
    }

    pub fn take_steps(&mut self) -> Vec<Step> {
        std::mem::take(&mut self.steps)
    }

    pub fn has_steps(&self) -> bool {
        !self.steps.is_empty()
    }

    pub fn wakes_at(&self) -> Instant {
        let again = self.entries.iter().filter_map(|entry| match entry.asks {
            Asks::AgainAt(at) => Some(at),
            _ => None,
        });
        let first = again.chain(self.retries_at).min();
        first.map_or(self.refreshes_at, |first| first.min(self.refreshes_at))
    }

    pub fn time_passed(&mut self, now: Instant) {
        if self.retries_at.is_some_and(|at| at <= now) {
            self.retries_at = None;
            if self.has_failed {
                self.restart();
            }
        }
        for entry in &mut self.entries {
            if matches!(entry.asks, Asks::AgainAt(at) if at <= now) {
                entry.asks = Asks::Waits;
                self.waiting.push_back(entry.candidate.ticket);
            }
        }
        if self.refreshes_at <= now {
            // Not one for each that was missed while the app was suspended.
            self.refreshes_at = now + REFRESH;
            if self.has_failed {
                self.restart();
            } else {
                let tickets = self.entries.iter().map(|entry| entry.candidate.ticket);
                for ticket in tickets.collect::<Vec<_>>() {
                    self.confirm(ticket);
                }
            }
        }
        self.ask_next();
    }

    pub fn hear(&mut self, heard: Heard, now: Instant) {
        match heard {
            Heard::Device(device) => self.resolve(device),
            Heard::Gone(key) => {
                self.remove(&key);
                self.publish();
            }
            Heard::Enumerated => {
                let note = "LAN browse enumeration complete";
                self.steps.push(Step::Note(note.to_owned()));
            }
            Heard::Failed => self.browse_failed(now),
        }
    }

    pub fn browse_failed(&mut self, now: Instant) {
        self.has_failed = true;
        if !std::mem::replace(&mut self.has_retried, true) {
            self.retries_at = Some(now + QUICK_RETRY);
        }
    }

    fn restart(&mut self) {
        self.steps.push(Step::StopBrowsing);
        for entry in std::mem::take(&mut self.entries) {
            self.drop_question(&entry);
        }
        self.publish();
        self.has_failed = false;
        self.steps.push(Step::Browse);
    }

    fn resolve(&mut self, device: Device) {
        let Some(id) = device.text.as_deref().and_then(rules::server_id) else {
            self.remove(&device.key);
            self.publish();
            return;
        };
        let addresses = device.addresses.unwrap_or_default();
        let origins = rules::origins(&addresses, device.port.unwrap_or_default());
        // Its addresses can come later than the rest.
        if origins.is_empty() {
            return;
        }
        let place = self.place(&device.key);
        let mut health = Health::default();
        if let Some(old) = place.map(|place| &self.entries[place]) {
            let known = &old.candidate;
            if known.id == id && known.name == device.name && known.origins == origins {
                return;
            }
            let row = old.health.row.as_ref();
            if known.id == id && row.is_some_and(|row| origins.contains(&row.address)) {
                health = old.health.clone();
            }
        }
        self.last_ticket += 1;
        let ticket = self.last_ticket;
        let entry = Entry {
            key: device.key,
            candidate: Candidate {
                ticket,
                id,
                name: device.name,
                origins,
            },
            health,
            asks: Asks::Nothing,
            attempts_left: 0,
        };
        match place {
            Some(place) => {
                let old = std::mem::replace(&mut self.entries[place], entry);
                self.drop_question(&old);
            }
            None => self.entries.push(entry),
        }
        self.publish();
        self.confirm(ticket);
        self.ask_next();
    }

    fn place(&self, key: &str) -> Option<usize> {
        self.entries.iter().position(|entry| entry.key == key)
    }

    fn entry(&mut self, ticket: u64) -> Option<&mut Entry> {
        let mut entries = self.entries.iter_mut();
        entries.find(|entry| entry.candidate.ticket == ticket)
    }

    fn remove(&mut self, key: &str) {
        if let Some(place) = self.place(key) {
            let entry = self.entries.remove(place);
            self.drop_question(&entry);
        }
    }

    fn drop_question(&mut self, entry: &Entry) {
        let ticket = entry.candidate.ticket;
        match entry.asks {
            Asks::IsAsked => self.steps.push(Step::Drop(ticket)),
            Asks::Waits => self.waiting.retain(|waits| *waits != ticket),
            Asks::Nothing | Asks::AgainAt(_) => {}
        }
    }

    /// Has a server asked, unless that is under way. One that isn't listed yet gets two attempts; for a listed one each
    /// refresh without an answer counts as a miss.
    fn confirm(&mut self, ticket: u64) {
        if let Some(entry) = self.entry(ticket)
            && entry.asks == Asks::Nothing
        {
            entry.attempts_left = if entry.health.row.is_none() { 2 } else { 1 };
            entry.asks = Asks::Waits;
            self.waiting.push_back(ticket);
        }
    }

    fn ask_next(&mut self) {
        while self.asked < SLOTS
            && let Some(ticket) = self.waiting.pop_front()
        {
            if let Some(entry) = self.entry(ticket) {
                entry.asks = Asks::IsAsked;
                let candidate = entry.candidate.clone();
                self.asked += 1;
                self.steps.push(Step::Ask(candidate));
            }
        }
    }

    pub fn answered(&mut self, ticket: u64, server: Option<FoundServer>, now: Instant) {
        self.asked = self.asked.saturating_sub(1);
        if let Some(entry) = self.entry(ticket) {
            entry.attempts_left = entry.attempts_left.saturating_sub(1);
            if server.is_none() && entry.attempts_left > 0 {
                entry.asks = Asks::AgainAt(now + SECOND_ATTEMPT);
            } else {
                let is_confirmed = server.is_some();
                entry.asks = Asks::Nothing;
                entry.health.confirm(server);
                let misses = entry.health.misses;
                let note = format!("LAN candidate confirmed={is_confirmed} misses={misses}");
                self.steps.push(Step::Note(note));
                self.publish();
            }
        }
        self.ask_next();
    }

    fn publish(&mut self) {
        let rows = rules::rows(self.entries.iter().map(|entry| &entry.health));
        self.steps.push(Step::Publish(rows));
    }
}

#[cfg(test)]
mod tests;
