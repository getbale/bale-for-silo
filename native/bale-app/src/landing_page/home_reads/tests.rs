use bale_core::http_request::Failure;

use super::*;
use crate::failure_text::refused;

const LOST: ApiError = ApiError::NoAnswer(Failure::Lost);

fn quiet(read: Option<Read>) -> Read {
    let read = read.expect("a read");
    assert!(read.is_quiet);
    read
}

/// Home on screen with an answer.
fn loaded() -> HomeReads {
    let mut reads = HomeReads::default();
    assert_eq!(reads.show(), None);
    let first = reads.begin().unwrap();
    assert!(reads.end(first.ticket, None));
    reads
}

#[test]
fn the_first_showing_does_not_read_twice() {
    let mut reads = HomeReads::default();
    let first = reads.begin().unwrap();
    assert!(!first.is_quiet && reads.is_loading());
    assert_eq!(reads.show(), None);
    assert_eq!(reads.begin(), None);
    assert!(reads.end(first.ticket, None));
    assert_eq!(reads.next(), None);
    assert!(!reads.is_loading());
}

#[test]
fn an_answer_before_the_first_showing_is_not_read_again() {
    let mut reads = HomeReads::default();
    let first = reads.begin().unwrap();
    assert!(reads.end(first.ticket, None));
    assert_eq!(reads.show(), None);
    assert_eq!(reads.next(), None);
}

#[test]
fn a_return_reads_once_and_quietly() {
    let mut reads = loaded();
    reads.hide();
    quiet(reads.show());
    assert_eq!(reads.show(), None);
    assert!(!reads.is_loading());
}

#[test]
fn a_return_during_the_first_read_does_not_read_again() {
    let mut reads = HomeReads::default();
    let first = reads.begin().unwrap();
    reads.show();
    reads.hide();
    assert_eq!(reads.show(), None);
    assert!(reads.end(first.ticket, None));
    assert_eq!(reads.next(), None);
}

#[test]
fn a_first_read_may_end_while_home_is_away() {
    let mut reads = HomeReads::default();
    let first = reads.begin().unwrap();
    reads.show();
    reads.hide();
    assert!(reads.end(first.ticket, None));
    assert_eq!(reads.next(), None);
    quiet(reads.show());
}

#[test]
fn however_often_something_changes_one_read_follows() {
    let mut reads = loaded();
    let read = quiet(reads.want());
    assert_eq!(reads.want(), None);
    assert_eq!(reads.want(), None);
    assert_eq!(reads.begin(), None);
    assert!(reads.end(read.ticket, None));
    let next = quiet(reads.next());
    assert!(reads.end(next.ticket, None));
    assert_eq!(reads.next(), None);
}

#[test]
fn a_read_that_ended_with_the_visit_counts_for_nothing() {
    let mut reads = loaded();
    let old = quiet(reads.want());
    reads.hide();
    let current = quiet(reads.show());
    assert!(!reads.end(old.ticket, None));
    assert!(!reads.end(old.ticket, Some(&LOST)));
    assert_eq!(reads.wait(), None);
    assert!(reads.end(current.ticket, None));
}

#[test]
fn what_changes_while_home_is_away_waits_for_its_return() {
    let mut reads = loaded();
    reads.hide();
    assert_eq!(reads.want(), None);
    assert_eq!(reads.next(), None);
    quiet(reads.show());
    assert_eq!(reads.next(), None);
}

#[test]
fn a_quiet_read_that_fails_is_made_again_after_one_two_and_four_seconds() {
    let mut reads = loaded();
    let mut read = quiet(reads.want());
    for seconds in [1, 2, 4] {
        assert!(reads.end(read.ticket, Some(&LOST)));
        let wait = reads.wait().unwrap();
        assert_eq!(wait.after, Duration::from_secs(seconds));
        // The retry covers what changes meanwhile.
        assert_eq!(reads.want(), None);
        assert_eq!(reads.next(), None);
        read = quiet(reads.retry(wait.ticket));
        assert_eq!(reads.wait(), None);
        assert_eq!(reads.retry(wait.ticket), None);
    }
    assert!(reads.end(read.ticket, Some(&refused(503, None, None))));
    assert_eq!((reads.wait(), reads.next()), (None, None));
}

#[test]
fn a_retry_with_an_answer_is_the_last_and_a_later_failure_starts_again() {
    let mut reads = loaded();
    let read = quiet(reads.want());
    assert!(reads.end(read.ticket, Some(&LOST)));
    let wait = reads.wait().unwrap();
    let retry = quiet(reads.retry(wait.ticket));
    assert!(reads.end(retry.ticket, None));
    assert_eq!((reads.wait(), reads.next()), (None, None));
    let read = quiet(reads.want());
    assert!(reads.end(read.ticket, Some(&LOST)));
    assert_eq!(reads.wait().unwrap().after, Duration::from_secs(1));
}

#[test]
fn only_what_can_pass_is_tried_again() {
    let is_retried = |error: &ApiError| {
        let mut reads = loaded();
        let read = quiet(reads.want());
        assert!(reads.end(read.ticket, Some(error)));
        reads.wait().is_some()
    };
    for (status, can_pass) in [
        (408, true),
        (429, true),
        (500, true),
        (502, true),
        (503, true),
        (599, true),
        (400, false),
        (401, false),
        (403, false),
        (404, false),
        (422, false),
    ] {
        assert_eq!(
            is_retried(&refused(status, None, None)),
            can_pass,
            "{status}"
        );
    }
    assert!(is_retried(&ApiError::NoAnswer(Failure::Timeout)));
    assert!(is_retried(&LOST));
    assert!(!is_retried(&ApiError::Unreadable));
}

#[test]
fn the_first_read_and_the_viewers_own_are_tried_again_quietly() {
    let mut reads = HomeReads::default();
    reads.show();
    for _ in 0..2 {
        let read = reads.begin().unwrap();
        assert!(!read.is_quiet && reads.end(read.ticket, Some(&LOST)));
        for seconds in [1, 2, 4] {
            let wait = reads.wait().unwrap();
            assert_eq!(wait.after, Duration::from_secs(seconds));
            let read = quiet(reads.retry(wait.ticket));
            assert!(!reads.is_loading());
            assert!(reads.end(read.ticket, Some(&LOST)));
        }
        assert_eq!((reads.wait(), reads.next()), (None, None));
    }
}

#[test]
fn a_first_read_that_fails_while_home_is_away_is_not_tried_again() {
    let mut reads = HomeReads::default();
    let first = reads.begin().unwrap();
    reads.show();
    reads.hide();
    assert!(reads.end(first.ticket, Some(&LOST)));
    assert_eq!((reads.wait(), reads.next()), (None, None));
    quiet(reads.show());
}

#[test]
fn a_read_after_a_failure_takes_the_place_of_a_quiet_one() {
    let mut reads = loaded();
    let read = quiet(reads.want());
    assert_eq!(reads.begin(), None);
    let own = reads.begin_anew().unwrap();
    assert!(!own.is_quiet && !reads.end(read.ticket, None));
    // The viewer's own goes on.
    assert_eq!(reads.begin_anew(), None);
    assert!(reads.end(own.ticket, Some(&LOST)));
    assert_eq!(reads.wait().unwrap().after, Duration::from_secs(1));
}

#[test]
fn leaving_drops_a_retry_and_the_return_reads_from_the_start() {
    let mut reads = loaded();
    let read = quiet(reads.want());
    assert!(reads.end(read.ticket, Some(&LOST)));
    let wait = reads.wait().unwrap();
    reads.hide();
    assert_eq!(reads.wait(), None);
    assert_eq!(reads.retry(wait.ticket), None);
    let back = quiet(reads.show());
    assert_eq!(reads.retry(wait.ticket), None);
    assert!(reads.end(back.ticket, Some(&LOST)));
    assert_eq!(reads.wait().unwrap().after, Duration::from_secs(1));
}

#[test]
fn the_viewers_own_read_takes_the_place_of_a_retry() {
    let mut reads = loaded();
    let read = quiet(reads.want());
    assert!(reads.end(read.ticket, Some(&LOST)));
    let wait = reads.wait().unwrap();
    let own = reads.begin().unwrap();
    assert!(!own.is_quiet && reads.is_loading());
    assert_eq!((reads.wait(), reads.retry(wait.ticket)), (None, None));
    assert!(reads.end(own.ticket, None));
    assert_eq!(reads.next(), None);
}
