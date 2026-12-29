//! How long an open waits for the media engine's canplay.
//!
//! A slow source is not a refusal: a film's open has no limit of its own and waits until its caller gives up, which is
//! when the app's start budget runs out or the viewer leaves. A caller that can't end
//! the wait has a limit.

use std::sync::atomic::{AtomicI32, Ordering};
use std::time::Duration;

/// How often the wait looks at the engine's answer and at its caller.
const LOOK_EVERY: Duration = Duration::from_millis(10);

/// What ends a wait that the engine does not answer.
#[derive(Clone, Copy)]
pub enum GiveUp<'a> {
    /// After this long.
    After(Duration),
    /// Once the caller writes anything but 0.
    WhenTold(&'a AtomicI32),
}

/// What the engine has said so far.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    CanPlay,
    Error,
}

/// How a wait ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    CanPlay,
    /// The engine refused the source.
    Error,
    /// The limit passed.
    TimedOut,
    /// The caller gave up.
    Cancelled,
}

impl Outcome {
    /// The word in the open's report.
    pub fn name(self) -> &'static str {
        match self {
            Self::CanPlay => "canplay",
            Self::Error => "error",
            Self::TimedOut => "timeout",
            Self::Cancelled => "cancelled",
        }
    }
}

/// Waits for the engine's answer, or until `give_up` says to stop. An answer that is there already counts first: a
/// film that opened in the same moment is an open film, and its caller closes it as one. `sleep` is
/// `std::thread::sleep`, but for the tests.
pub fn wait(
    answer: impl Fn() -> Option<Answer>,
    give_up: GiveUp,
    mut sleep: impl FnMut(Duration),
) -> Outcome {
    let mut waited = Duration::ZERO;
    let started = std::time::Instant::now();
    loop {
        match answer() {
            Some(Answer::CanPlay) => return Outcome::CanPlay,
            Some(Answer::Error) => return Outcome::Error,
            None => {}
        }
        match give_up {
            // The clock counts, or the sleeps where a test only pretends them.
            GiveUp::After(limit) if started.elapsed().max(waited) >= limit => {
                return Outcome::TimedOut;
            }
            GiveUp::WhenTold(flag) if flag.load(Ordering::Acquire) != 0 => {
                return Outcome::Cancelled;
            }
            _ => {}
        }
        sleep(LOOK_EVERY);
        waited += LOOK_EVERY;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// Waits for an engine that answers after `answers_after` looks; returns the outcome and the time slept.
    fn waited(
        answers_after: Option<(u32, Answer)>,
        give_up: GiveUp,
        mut each: impl FnMut(u32),
    ) -> (Outcome, Duration) {
        let looks = Cell::new(0);
        let mut slept = Duration::ZERO;
        let outcome = wait(
            || {
                looks.set(looks.get() + 1);
                answers_after.and_then(|(at, answer)| (looks.get() > at).then_some(answer))
            },
            give_up,
            |time| {
                slept += time;
                each(looks.get());
            },
        );
        (outcome, slept)
    }

    #[test]
    fn a_film_that_takes_longer_than_the_old_limit_still_opens() {
        let told = AtomicI32::new(0);
        // 40 seconds of looks: the 20 seconds that used to count as a refusal are long gone.
        let (outcome, slept) = waited(
            Some((4_000, Answer::CanPlay)),
            GiveUp::WhenTold(&told),
            |_| {},
        );
        assert_eq!(outcome, Outcome::CanPlay);
        assert_eq!(slept, Duration::from_secs(40));
    }

    #[test]
    fn the_caller_ends_a_film_that_never_answers() {
        let told = AtomicI32::new(0);
        let (outcome, slept) = waited(None, GiveUp::WhenTold(&told), |look| {
            if look == 4_500 {
                told.store(1, Ordering::Release);
            }
        });
        assert_eq!(outcome, Outcome::Cancelled);
        assert_eq!(slept, Duration::from_secs(45), "at the next look");
        assert_eq!(outcome.name(), "cancelled");
    }

    #[test]
    fn a_refusal_ends_the_wait_at_once_and_is_not_a_cancel() {
        let told = AtomicI32::new(0);
        let (outcome, slept) = waited(Some((0, Answer::Error)), GiveUp::WhenTold(&told), |_| {});
        assert_eq!((outcome, slept), (Outcome::Error, Duration::ZERO));
    }

    #[test]
    fn an_answer_counts_before_a_cancel_of_the_same_moment() {
        let told = AtomicI32::new(1);
        let (outcome, _) = waited(Some((0, Answer::CanPlay)), GiveUp::WhenTold(&told), |_| {});
        assert_eq!(outcome, Outcome::CanPlay);
    }

    #[test]
    fn an_open_that_nobody_can_end_stops_at_its_limit() {
        let (outcome, slept) = waited(None, GiveUp::After(Duration::from_secs(20)), |_| {});
        assert_eq!(outcome, Outcome::TimedOut);
        assert_eq!(slept, Duration::from_secs(20));
    }
}
