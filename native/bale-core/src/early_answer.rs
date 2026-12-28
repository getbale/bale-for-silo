//! An answer that is asked for before the page that needs it is there. Whoever needs it first takes it, or waits for it; the
//! next one asks the server again.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use crate::api::{ApiError, Stop};

/// How often whoever waits looks whether it was stopped.
const STOP_CHECK: Duration = Duration::from_millis(50);

pub struct Early<T>(Mutex<Option<Arc<Asked<T>>>>);

struct Asked<T> {
    stop: Stop,
    place: Mutex<Place<T>>,
    is_over: Condvar,
}

enum Place<T> {
    Asking,
    Answered(Result<T, ApiError>),
    /// Taken, or whoever asked was interrupted.
    Empty,
}

/// Held by whoever asks the server. Dropped without an answer, it leaves the others to ask themselves.
pub struct Question<T>(Arc<Asked<T>>);

pub struct Taken<T> {
    pub answer: Result<T, ApiError>,
    /// It wasn't there yet, so it is as new as one that was asked for now.
    pub was_awaited: bool,
}

impl<T> Default for Early<T> {
    fn default() -> Self {
        Self(Mutex::default())
    }
}

impl<T> Asked<T> {
    fn place(&self) -> MutexGuard<'_, Place<T>> {
        self.place.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn put(&self, end: Place<T>) {
        *self.place() = end;
        self.is_over.notify_all();
    }
}

impl<T> Early<T> {
    fn swap(&self, next: Option<Arc<Asked<T>>>) -> Option<Arc<Asked<T>>> {
        let mut asked = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        std::mem::replace(&mut *asked, next)
    }

    /// From now on, whoever needs the answer waits for this question.
    pub fn begin(&self) -> Question<T> {
        let asked = Arc::new(Asked {
            stop: Stop::default(),
            place: Mutex::new(Place::Asking),
            is_over: Condvar::new(),
        });
        if let Some(before) = self.swap(Some(asked.clone())) {
            before.stop.stop();
        }
        Question(asked)
    }

    /// Nobody needs it any more, or it may be old: the request ends, and its answer is dropped.
    pub fn forget(&self) {
        if let Some(asked) = self.swap(None) {
            asked.stop.stop();
        }
    }

    /// The answer, once. None: nobody has asked, or the question ended without one.
    pub fn take(&self, stop: &Stop) -> Option<Taken<T>> {
        let asked = self.swap(None)?;
        let mut was_awaited = false;
        let mut place = asked.place();
        while matches!(*place, Place::Asking) {
            if stop.is_stopped() {
                drop(place);
                // It was the only one that waited.
                asked.stop.stop();
                let answer = Err(ApiError::Stopped);
                return Some(Taken {
                    answer,
                    was_awaited,
                });
            }
            was_awaited = true;
            let waited = asked.is_over.wait_timeout(place, STOP_CHECK);
            place = waited.unwrap_or_else(PoisonError::into_inner).0;
        }
        match std::mem::replace(&mut *place, Place::Empty) {
            Place::Answered(answer) => Some(Taken {
                answer,
                was_awaited,
            }),
            Place::Asking | Place::Empty => None,
        }
    }
}

impl<T> Question<T> {
    /// Ends the request when nobody needs the answer any more.
    pub fn stop(&self) -> &Stop {
        &self.0.stop
    }

    pub fn answer(self, answer: Result<T, ApiError>) {
        self.0.put(Place::Answered(answer));
    }
}

impl<T> Drop for Question<T> {
    fn drop(&mut self) {
        let is_open = matches!(*self.0.place(), Place::Asking);
        if is_open {
            self.0.put(Place::Empty);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::thread;

    use super::*;

    fn number(taken: Option<Taken<i32>>) -> Option<(i32, bool)> {
        taken.map(|taken| (taken.answer.unwrap(), taken.was_awaited))
    }

    #[test]
    fn an_answer_is_taken_once() {
        let early = Early::default();
        early.begin().answer(Ok(1));
        assert_eq!(number(early.take(&Stop::default())), Some((1, false)));
        assert_eq!(number(early.take(&Stop::default())), None);
    }

    #[test]
    fn whoever_comes_before_the_answer_waits_for_it() {
        let early = Arc::new(Early::default());
        let question = early.begin();
        let waits = {
            let early = early.clone();
            thread::spawn(move || number(early.take(&Stop::default())))
        };
        thread::sleep(STOP_CHECK * 2);
        question.answer(Ok(2));
        assert_eq!(waits.join().unwrap(), Some((2, true)));
    }

    #[test]
    fn a_question_that_is_interrupted_leaves_nobody_waiting() {
        let early = Early::<i32>::default();
        drop(early.begin());
        assert!(early.take(&Stop::default()).is_none());
    }

    #[test]
    fn a_failure_is_an_answer_too() {
        let early = Early::<i32>::default();
        early.begin().answer(Err(ApiError::Unreadable));
        let taken = early.take(&Stop::default()).unwrap();
        assert!(matches!(taken.answer, Err(ApiError::Unreadable)));
    }

    #[test]
    fn what_is_forgotten_or_asked_again_ends() {
        let early = Early::<i32>::default();
        let first = early.begin();
        let second = early.begin();
        assert!(first.stop().is_stopped() && !second.stop().is_stopped());
        early.forget();
        assert!(second.stop().is_stopped());
        second.answer(Ok(1));
        first.answer(Ok(2));
        assert!(early.take(&Stop::default()).is_none());
    }

    #[test]
    fn whoever_waits_can_be_stopped_and_ends_the_request() {
        let early = Early::<i32>::default();
        let question = early.begin();
        let stop = Stop::default();
        stop.stop();
        let taken = early.take(&stop).unwrap();
        assert!(matches!(taken.answer, Err(ApiError::Stopped)));
        assert!(question.stop().is_stopped());
    }
}
