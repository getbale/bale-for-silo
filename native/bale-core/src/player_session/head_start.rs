//! What the server offers a viewer's player. A start asks it first, and can do so before the rest of the start is known:
//! neither the title's read, nor the player's fade, nor the last play's stop changes that answer.

use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde::{Serialize, Serializer};

use super::connection::Connection;
use super::contract::PROTOCOL_VERSION;
use super::error::SessionError;
use super::features;
use crate::api::Stop;
use crate::login_source::Renewal;
use crate::playback_calls::session::{self, Capabilities};

/// How long after the asking an answer still counts.
const LIFETIME: Duration = Duration::from_secs(30);
/// How often somebody who waits for a head start looks whether they were called off.
const STOP_CHECK: Duration = Duration::from_millis(50);

/// The answer, and how long the server took for it.
type Read = (Arc<Capabilities>, Duration);

/// A question that went out before its start. A read that fails is nobody's failure: the start asks again.
pub struct HeadStart {
    asked: Instant,
    calls_off: Arc<Stop>,
    /// `Some(None)`: it failed.
    read: Mutex<Option<Option<Read>>>,
    answered: Condvar,
}

impl HeadStart {
    pub fn new(calls_off: Arc<Stop>) -> Self {
        HeadStart {
            asked: Instant::now(),
            calls_off,
            read: Mutex::default(),
            answered: Condvar::new(),
        }
    }

    pub fn run(&self, server: &Connection) {
        let read = read(server, &self.calls_off).ok();
        *self.read.lock().unwrap_or_else(PoisonError::into_inner) = Some(read);
        self.answered.notify_all();
    }

    pub fn is_expired(&self) -> bool {
        self.asked.elapsed() >= LIFETIME
    }

    /// As if it had been asked for `by` earlier.
    #[cfg(test)]
    pub fn age(&mut self, by: Duration) {
        self.asked -= by;
    }

    pub fn call_off(&self) {
        self.calls_off.stop();
    }

    /// Waits for an answer that is on its way, as the start would for its own. `None`: the start has to ask itself.
    fn take(&self, stop: &Stop) -> Result<Option<Read>, SessionError> {
        if self.is_expired() {
            return self.unless_called_off(None);
        }
        let mut read = self.read.lock().unwrap_or_else(PoisonError::into_inner);
        loop {
            if let Some(read) = read.as_ref() {
                return self.unless_called_off(read.clone());
            }
            if stop.is_stopped() {
                return Err(SessionError::STOPPED);
            }
            let waited = self.answered.wait_timeout(read, STOP_CHECK);
            read = waited.unwrap_or_else(PoisonError::into_inner).0;
        }
    }

    /// Nothing is asked anymore for a start that won't happen.
    fn unless_called_off(&self, read: Option<Read>) -> Result<Option<Read>, SessionError> {
        match self.calls_off.is_stopped() {
            true => Err(SessionError::STOPPED),
            false => Ok(read),
        }
    }
}

fn read(server: &Connection, stop: &Stop) -> Result<Read, SessionError> {
    let asked = Instant::now();
    let capabilities = server.ask(stop, Renewal::Once, session::capabilities)?;
    let nothing = SessionError::Impossible("The server returned no playback capabilities.");
    Ok((Arc::new(capabilities.ok_or(nothing)?), asked.elapsed()))
}

#[derive(Serialize)]
pub struct Offer {
    #[serde(serialize_with = "shared")]
    pub capabilities: Arc<Capabilities>,
    /// A head start brought it.
    pub is_early: bool,
    pub took_ms: f64,
}

fn shared<S: Serializer>(capabilities: &Capabilities, serializer: S) -> Result<S::Ok, S::Error> {
    capabilities.serialize(serializer)
}

/// `head_start`'s answer, or one that is asked for now when that doesn't count.
pub fn offer(
    server: &Connection,
    stop: &Stop,
    head_start: Option<&HeadStart>,
) -> Result<Offer, SessionError> {
    let early = match head_start {
        Some(head_start) => head_start.take(stop)?,
        None => None,
    };
    let is_early = early.is_some();
    let (capabilities, took) = match early {
        Some(early) => early,
        None => read(server, stop)?,
    };
    server.check()?;
    Ok(Offer {
        capabilities,
        is_early,
        took_ms: took.as_secs_f64() * 1000.0,
    })
}

/// Bale plays only with numbered samples (SequencedPlayback.kt), and never falls back to the older protocol. The
/// installation is the server's own: another one means that the server was set up anew.
pub fn admit(capabilities: &Capabilities, installation: &str) -> Result<(), SessionError> {
    let (versions, features) = (&capabilities.protocol_versions, &capabilities.features);
    let speaks = versions.iter().flatten().flatten();
    let is_admitted = capabilities.allowed == Some(true)
        && capabilities.state == Some("available")
        && speaks
            .copied()
            .any(|version| version == i64::from(PROTOCOL_VERSION))
        && (features.iter().flatten().flatten()).any(|name| name == features::SEQUENCED_PROGRESS);
    if !is_admitted {
        let refused = "Sequenced video playback is unavailable for this profile.";
        return Err(SessionError::Impossible(refused));
    }
    if capabilities.installation_id.as_deref() != Some(installation) {
        let other = "The playback installation does not match the server capabilities.";
        return Err(SessionError::Impossible(other));
    }
    Ok(())
}
