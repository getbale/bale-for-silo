//! The titles read lately, and what the viewer has changed since (in C#: `DetailFeed`). It belongs to the session: a card's
//! hero, the title's page and the player ask for the same title within seconds, and a change made on one page counts on
//! all.

use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use super::state::{StateArguments, state};
use super::{TitleArguments, title};
use crate::api::{Api, ApiError, Stop};
use crate::catalog::TitleState;
use crate::catalog::title::Title;
use crate::page_calls::profile_of;

/// How long a title is used before it is read again.
const LIFE: Duration = Duration::from_secs(5 * 60);
const CAPACITY: usize = 40;
/// How long a read waits for the writes on their way (SeriesTrackChoiceWriter.kt, LOAD_FLUSH_TIMEOUT_MS).
const SETTLE: Duration = Duration::from_millis(1500);

#[derive(Clone, Default)]
pub struct TitleMemory(Arc<Shared>);

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    /// A read has its answer, or a write is over.
    changed: Condvar,
}

#[derive(Default)]
struct State {
    kept: HashMap<Key, Kept>,
    /// Counts what was dropped because it may be old.
    forgotten: u64,
    changes: u64,
    writes: Writes,
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct Key {
    /// A title has the viewer's progress.
    profile: Option<String>,
    id: String,
    /// The library it was opened from: a server set to do so lists that library's files alone.
    library: Option<String>,
}

#[derive(Clone)]
struct Kept {
    since: Instant,
    /// Empty while it is being read.
    answer: Arc<OnceLock<Result<Arc<Title>, ApiError>>>,
}

/// The writes on their way, by the order in which they began.
#[derive(Default)]
struct Writes {
    begun: u64,
    flags: BTreeSet<u64>,
    tracks: BTreeSet<u64>,
}

impl State {
    /// The entry of a title, and whether whoever asks has to read it.
    fn entry(&mut self, key: &Key, now: Instant) -> (Kept, bool) {
        if let Some(kept) = self.kept.get(key).filter(|kept| kept.is_usable(now)) {
            return (kept.clone(), false);
        }
        (self.keep(key.clone(), OnceLock::new(), now), true)
    }

    fn keep(
        &mut self,
        key: Key,
        answer: OnceLock<Result<Arc<Title>, ApiError>>,
        now: Instant,
    ) -> Kept {
        if self.kept.len() >= CAPACITY && !self.kept.contains_key(&key) {
            let oldest = self.kept.iter().min_by_key(|(_, kept)| kept.since);
            if let Some(oldest) = oldest.map(|(key, _)| key.clone()) {
                self.kept.remove(&oldest);
            }
        }
        let kept = Kept {
            since: now,
            answer: Arc::new(answer),
        };
        self.kept.insert(key, kept.clone());
        kept
    }

    fn forget_all(&mut self) {
        self.kept.clear();
        self.forgotten += 1;
    }
}

impl Kept {
    /// One that failed is asked for again.
    fn is_usable(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.since) < LIFE
            && !matches!(self.answer.get(), Some(Err(_)))
    }
}

impl TitleMemory {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    // ---- Titles

    /// The title, read unless it was within the last minutes. One that is being read isn't asked for again: this waits for
    /// the answer.
    pub fn title(&self, api: Api, arguments: &TitleArguments) -> Result<Arc<Title>, ApiError> {
        let (kept, is_mine) = self.state().entry(&key(api, arguments), Instant::now());
        if is_mine {
            let reading = Reading {
                memory: self,
                kept: &kept,
            };
            // Others may wait for it by then, so it goes on when the one who asked first leaves.
            let stop = Stop::default();
            reading.answer(title(Api { stop: &stop, ..api }, arguments).map(Arc::new));
        }
        let mut state = self.state();
        loop {
            if let Some(answer) = kept.answer.get() {
                return answer.clone();
            }
            state = self
                .0
                .changed
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// The title when it is here already, without a wait.
    pub fn title_at_hand(&self, api: Api, arguments: &TitleArguments) -> Option<Arc<Title>> {
        let state = self.state();
        let kept = state.kept.get(&key(api, arguments))?;
        let kept = kept.is_usable(Instant::now()).then_some(kept)?;
        kept.answer.get()?.as_ref().ok().cloned()
    }

    /// The title as the server has it now, and once more when something is written meanwhile.
    pub fn title_now(&self, api: Api, arguments: &TitleArguments) -> Result<Arc<Title>, ApiError> {
        loop {
            let changes = self.changes();
            self.forget(&arguments.id);
            let title = self.title(api, arguments)?;
            if changes == self.changes() {
                return Ok(title);
            }
        }
    }

    /// Reads what this title's page asks for first: the title and, for an episode or a season, the series the page
    /// becomes. A failure is left for the page to meet.
    pub fn read_page_ahead(&self, api: Api, arguments: &TitleArguments) -> Result<(), ApiError> {
        let title = self.title(api, arguments)?;
        if let Some(series) = title.series_entry() {
            let series = TitleArguments {
                id: series.series_id.to_owned(),
                library_id: arguments.library_id.clone(),
                backdrop_width: arguments.backdrop_width,
            };
            self.title(api, &series)?;
        }
        Ok(())
    }

    /// [`state`](super::state), whose titles are kept too, unless something was dropped meanwhile: then they may be old
    /// already.
    pub fn title_state(
        &self,
        api: Api,
        arguments: &StateArguments,
    ) -> Result<TitleState, ApiError> {
        let forgotten = self.state().forgotten;
        let read = state(api, arguments)?;
        let mut state = self.state();
        if state.forgotten == forgotten {
            for title in [Some(&read.title), read.playing.as_ref()]
                .into_iter()
                .flatten()
            {
                let key = Key {
                    profile: profile_of(api),
                    id: title.content_id.clone(),
                    library: arguments.library_id.clone(),
                };
                state.keep(key, OnceLock::from(Ok(Arc::clone(title))), Instant::now());
            }
        }
        Ok(read)
    }

    /// Drops a title whose next read must be fresh: the player may have moved its position.
    pub fn forget(&self, id: &str) {
        let mut state = self.state();
        state.kept.retain(|key, _| key.id != id);
        state.forgotten += 1;
    }

    /// Drops every title: a write to one also changes what others answer (an episode's watched state counts in its series),
    /// and a read already on its way may still carry the old state.
    pub fn forget_all(&self) {
        self.state().forget_all();
    }

    // ---- Changes

    /// Another number than before: what a page shows may be old. It moves when a write begins and when it ends, and when
    /// the player closes.
    pub fn changes(&self) -> u64 {
        self.state().changes
    }

    pub fn note_change(&self) {
        self.state().changes += 1;
    }

    /// A write of the viewer's flags begins. It is over when the value is dropped, which also forgets every title: the
    /// server may have taken a write that failed too.
    pub fn begin_flag(&self) -> Write {
        self.begin(false)
    }

    /// A write of a track choice begins. They go to the server one after the other ([`Write::wait_for_turn`]), so that of
    /// two quick picks the older can't be the one that stays.
    pub fn begin_track(&self) -> Write {
        self.begin(true)
    }

    fn begin(&self, is_track: bool) -> Write {
        let mut state = self.state();
        state.changes += 1;
        state.writes.begun += 1;
        let number = state.writes.begun;
        state.writes.of(is_track).insert(number);
        Write {
            memory: self.clone(),
            number,
            is_track,
        }
    }

    /// Waits for the writes already on their way, so that a read after it has them in its answer; not for long.
    pub fn settle(&self) {
        self.wait_for(SETTLE, |writes, last| {
            let before = |of: &BTreeSet<u64>| of.first().is_some_and(|&number| number <= last);
            before(&writes.flags) || before(&writes.tracks)
        });
    }

    /// [`settle`](Self::settle) for the track choices alone, which are all that a start of the player depends on.
    pub fn settle_tracks(&self) {
        self.wait_for(SETTLE, |writes, last| {
            writes.tracks.first().is_some_and(|&number| number <= last)
        });
    }

    /// Waits while `goes_on`, which gets the number of the last write that had begun.
    fn wait_for(&self, time: Duration, goes_on: impl Fn(&Writes, u64) -> bool) {
        let state = self.state();
        let last = state.writes.begun;
        let waiting = |state: &mut State| goes_on(&state.writes, last);
        drop(self.0.changed.wait_timeout_while(state, time, waiting));
    }
}

fn key(api: Api, arguments: &TitleArguments) -> Key {
    Key {
        profile: profile_of(api),
        id: arguments.id.clone(),
        library: arguments.library_id.clone(),
    }
}

/// Whoever reads a title for all who wait for it. They get an answer in any case.
struct Reading<'a> {
    memory: &'a TitleMemory,
    kept: &'a Kept,
}

impl Reading<'_> {
    fn answer(self, answer: Result<Arc<Title>, ApiError>) {
        _ = self.kept.answer.set(answer);
    }
}

impl Drop for Reading<'_> {
    fn drop(&mut self) {
        // Only after a panic is there none yet.
        _ = self.kept.answer.set(Err(ApiError::Unreadable));
        // Whoever has just looked for the answer in vain waits by now.
        drop(self.memory.state());
        self.memory.0.changed.notify_all();
    }
}

impl Writes {
    fn of(&mut self, is_track: bool) -> &mut BTreeSet<u64> {
        if is_track {
            &mut self.tracks
        } else {
            &mut self.flags
        }
    }
}

/// A write on its way to the server.
pub struct Write {
    memory: TitleMemory,
    number: u64,
    is_track: bool,
}

impl Write {
    /// Waits until the track choices before this one are over. A flag has no turn to wait for.
    pub fn wait_for_turn(&self) {
        let state = self.memory.state();
        let waiting = |state: &mut State| {
            let first = state.writes.tracks.first();
            self.is_track && first.is_some_and(|&first| first < self.number)
        };
        drop(self.memory.0.changed.wait_while(state, waiting));
    }
}

impl Drop for Write {
    fn drop(&mut self) {
        let mut state = self.memory.state();
        state.writes.of(self.is_track).remove(&self.number);
        state.forget_all();
        state.changes += 1;
        drop(state);
        self.memory.0.changed.notify_all();
    }
}

#[cfg(test)]
mod tests;
