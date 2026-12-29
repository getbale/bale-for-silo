//! What Bale remembers of Requests for one viewer, a profile of an account: what the server lets them do, their own
//! requests, and which changes are on their way or were never confirmed. The calls and the pages these made share it, so
//! that a page answers by what is known at the moment it is asked.
//!
//! The time comes in as a parameter: nothing here waits.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use super::own_requests::OwnRequest;
use crate::api::ApiError;
use crate::catalog::wire::Stamp;
use crate::request_presentation::{Display, is_removable_failure};

/// How long the list of own requests counts as read.
const LIST_COUNTS: Duration = Duration::from_secs(30);
/// How long a change nobody confirmed can't be made again: the server may have made it.
const HOLD_LASTS: Duration = Duration::from_secs(60);

/// A session's memory of Requests.
#[derive(Default)]
pub struct RequestsMemory(Arc<Mutex<State>>);

/// One viewer's hold on the memory. Once another viewer came it is over: it reads nothing any more and changes nothing.
/// The default is one of a memory of its own.
#[derive(Clone, Debug, Default)]
pub struct Viewer {
    memory: Arc<Mutex<State>>,
    number: u64,
}

#[derive(Debug, Default)]
pub struct State {
    /// Whose memory this is. The caller counts it up with every change of account or profile.
    viewer: u64,
    features: Features,
    own: Vec<Arc<OwnRequest>>,
    /// When `own` was read; None once a change of the viewer's own made it out of date.
    read_at: Option<Instant>,
    /// Submissions nobody confirmed.
    submissions: HashMap<TitleId, Instant>,
    /// Cancellations nobody confirmed, by request.
    cancellations: HashMap<String, HeldCancellation>,
    under_way: HashSet<Write>,
    /// How many changes the server confirmed.
    writes: u64,
    /// How often `own` changed.
    changes: u64,
}

/// What the server lets the viewer do.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Features {
    pub enabled: bool,
    /// Never without `enabled`, like `remove`.
    pub follow: bool,
    /// Take a failed request off the list.
    pub remove: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TitleId {
    pub media_type: String,
    pub tmdb_id: i64,
}

#[derive(Debug)]
struct HeldCancellation {
    since: Instant,
    /// The request's when the cancellation was sent: another one means that something became of it.
    updated_at: Option<Stamp>,
}

/// A change of which one at a time may be on its way.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Write {
    Create(TitleId),
    Cancel(String),
    Follow(TitleId),
    /// Of any request.
    Remove,
}

/// Marks a change as on its way until the call that makes it ends, however it does.
#[derive(Debug)]
pub struct UnderWay {
    viewer: Viewer,
    write: Write,
}

/// What the memory adds to a title.
#[derive(Clone, Debug, Default)]
pub struct Standing {
    /// The viewer's own request for it: the active one, else the newest.
    pub own: Option<Arc<OwnRequest>>,
    pub follow_supported: bool,
    pub submission_held: bool,
    pub cancellation_held: bool,
}

impl RequestsMemory {
    /// A viewer with a greater number than the last starts with an empty memory; one with a smaller number is over.
    pub fn viewer(&self, number: u64) -> Result<Viewer, ApiError> {
        let mut state = lock(&self.0);
        if number > state.viewer {
            *state = State {
                viewer: number,
                ..State::default()
            };
        }
        drop(state);
        let viewer = Viewer {
            memory: Arc::clone(&self.0),
            number,
        };
        viewer.check()?;
        Ok(viewer)
    }

    /// Whether the server takes requests from this viewer, as far as it was asked ([`super::status`]).
    pub fn are_on(&self, number: u64) -> bool {
        let state = lock(&self.0);
        state.viewer == number && state.features.enabled
    }
}

fn lock(memory: &Mutex<State>) -> MutexGuard<'_, State> {
    memory.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Viewer {
    /// The error is `Stopped` once another viewer came.
    pub fn state(&self) -> Result<MutexGuard<'_, State>, ApiError> {
        let state = lock(&self.memory);
        if state.viewer == self.number {
            Ok(state)
        } else {
            Err(ApiError::Stopped)
        }
    }

    pub fn check(&self) -> Result<(), ApiError> {
        self.state().map(drop)
    }

    /// Marks `write` as on its way. None when the memory doesn't allow it now, or when one like it is on its way.
    pub fn begin(
        &self,
        write: Write,
        allows: impl FnOnce(&State) -> bool,
    ) -> Result<Option<UnderWay>, ApiError> {
        let mut state = self.state()?;
        let begins = allows(&state) && state.under_way.insert(write.clone());
        drop(state);
        Ok(begins.then(|| UnderWay {
            viewer: self.clone(),
            write,
        }))
    }
}

impl Drop for UnderWay {
    fn drop(&mut self) {
        // Another viewer's marks are their own.
        if let Ok(mut state) = self.viewer.state() {
            state.under_way.remove(&self.write);
        }
    }
}

impl State {
    pub fn features(&self) -> Features {
        self.features
    }

    pub fn set_features(&mut self, features: Features) {
        self.features = features;
    }

    pub fn own(&self) -> &[Arc<OwnRequest>] {
        &self.own
    }

    pub fn request(&self, id: &str) -> Option<&Arc<OwnRequest>> {
        self.own.iter().find(|request| request.id() == id)
    }

    /// What [`keep_list`](Self::keep_list) wants to know of the moment a read began.
    pub fn writes(&self) -> u64 {
        self.writes
    }

    /// Another number than before: `own` changed in between.
    pub fn changes(&self) -> u64 {
        self.changes
    }

    pub fn list_counts(&self, now: Instant) -> bool {
        self.read_at.is_some_and(|at| now - at < LIST_COUNTS)
    }

    /// Takes over a list whose read began when `writes` changes were confirmed. One confirmed during the read may be
    /// missing in it, so then the memory's own stays.
    pub fn keep_list(&mut self, list: Vec<Arc<OwnRequest>>, writes: u64, now: Instant) {
        if writes != self.writes {
            return;
        }
        self.own = list;
        self.changes += 1;
        self.read_at = Some(now);
        let own = &self.own;
        self.cancellations.retain(|id, held| {
            let request = own.iter().find(|request| request.id() == id);
            request.is_some_and(|request| held.holds(request, now))
        });
    }

    /// The server confirmed a new request, or the cancellation of one.
    pub fn confirm(&mut self, request: OwnRequest) {
        self.writes += 1;
        self.changes += 1;
        self.own.retain(|own| own.id() != request.id());
        self.own.push(Arc::new(request));
        self.read_at = None;
    }

    /// The request is gone. The list without it is as exact as it was.
    pub fn confirm_removal(&mut self, id: &str) {
        self.writes += 1;
        self.changes += 1;
        self.own.retain(|own| own.id() != id);
    }

    pub fn hold_submission(&mut self, title: TitleId, now: Instant) {
        self.submissions.insert(title, now);
    }

    pub fn hold_cancellation(&mut self, request: &OwnRequest, now: Instant) {
        let held = HeldCancellation {
            since: now,
            updated_at: request.updated_at.clone(),
        };
        self.cancellations.insert(request.id().to_owned(), held);
    }

    /// Whether the memory has nothing against asking for `title`. What the server says of the title is not in it.
    pub fn allows_create(&self, title: &TitleId, now: Instant) -> bool {
        let is_held = self
            .submissions
            .get(title)
            .is_some_and(|&since| !is_over(since, now));
        let is_on_its_way = self
            .request_for(title)
            .is_some_and(|own| own.is_active() && own.progress.display.in_motion());
        self.features.enabled
            && !is_held
            && !is_on_its_way
            && !self.under_way.contains(&Write::Create(title.clone()))
    }

    pub fn allows_cancel(&self, request: &OwnRequest, now: Instant) -> bool {
        let id = request.id();
        let held = self.cancellations.get(id);
        self.features.enabled
            && request.progress.display == Display::Pending
            && held.is_none_or(|held| is_over(held.since, now))
            && !self.under_way.contains(&Write::Cancel(id.to_owned()))
    }

    /// `MyRequestsUiState.canRemove`: a failed request that delivered nothing, on a server that takes removals.
    pub fn allows_remove(&self, request: &OwnRequest) -> bool {
        self.features.remove
            && is_removable_failure(&request.record)
            && !self.under_way.contains(&Write::Remove)
    }

    pub fn request_for(&self, title: &TitleId) -> Option<&Arc<OwnRequest>> {
        let own = self.own.iter().filter(|request| request.title == *title);
        // The first one of equals, as LINQ's stable order has it; a request without a time comes last.
        own.reduce(|best, request| {
            if request.rank() > best.rank() {
                request
            } else {
                best
            }
        })
    }

    /// `can_be_requested`: whether the title can, with that own request and for all that the server says. Once it can't,
    /// a submission nobody confirmed is settled.
    pub fn standing(
        &mut self,
        title: &TitleId,
        now: Instant,
        can_be_requested: impl FnOnce(Option<&OwnRequest>) -> bool,
    ) -> Standing {
        let own = self.request_for(title).cloned();
        let submission = self.submissions.get(title);
        let submission_held = submission.is_some_and(|&since| !is_over(since, now))
            && can_be_requested(own.as_deref());
        if !submission_held {
            self.submissions.remove(title);
        }
        let cancellation_held = own.as_ref().is_some_and(|own| {
            let held = self.cancellations.get(own.id());
            held.is_some_and(|held| held.holds(own, now))
        });
        if let Some(own) = own.as_ref().filter(|_| !cancellation_held) {
            self.cancellations.remove(own.id());
        }
        Standing {
            own,
            follow_supported: self.features.follow,
            submission_held,
            cancellation_held,
        }
    }
}

impl HeldCancellation {
    /// Until the request changes.
    fn holds(&self, request: &OwnRequest, now: Instant) -> bool {
        !is_over(self.since, now) && request.updated_at == self.updated_at
    }
}

fn is_over(since: Instant, now: Instant) -> bool {
    now - since >= HOLD_LASTS
}

#[cfg(test)]
pub mod tests;
