use super::*;

#[test]
fn reads_run_one_at_a_time_and_a_second_follows_the_first() {
    let mut reads = FeedReads::default();
    assert!(reads.begin());
    assert!(!reads.begin() && !reads.begin());
    assert!(reads.takes());
    assert!(reads.end());
    assert!(reads.begin() && reads.takes());
    assert!(!reads.end());
}

#[test]
fn an_answer_from_before_a_change_is_dropped_and_read_again() {
    let mut reads = FeedReads::default();
    assert!(reads.begin());
    reads.begin_change();
    assert!(!reads.takes());
    // The server doesn't have the change yet: a read now would bring the old card back.
    assert!(!reads.end());
    assert!(!reads.begin());
    assert!(reads.end_change(false));
    assert!(reads.begin() && reads.takes());
}

#[test]
fn an_answer_that_outlives_the_change_is_still_from_before_it() {
    let mut reads = FeedReads::default();
    assert!(reads.begin());
    reads.begin_change();
    assert!(!reads.end_change(true));
    assert!(!reads.takes());
    assert!(reads.end());
}

#[test]
fn only_a_change_that_can_move_other_cards_reads_again() {
    for moves_cards in [true, false] {
        let mut reads = FeedReads::default();
        reads.begin_change();
        assert_eq!(reads.end_change(moves_cards), moves_cards);
    }
}

#[test]
fn a_refresh_waits_for_every_change() {
    let mut reads = FeedReads::default();
    reads.begin_change();
    reads.begin_change();
    assert!(!reads.end_change(true));
    assert!(reads.end_change(false));
}

#[test]
fn a_read_ends_with_the_visit_and_a_change_does_not() {
    let mut reads = FeedReads::default();
    assert!(reads.begin());
    reads.leave();
    assert!(!reads.takes());
    assert!(reads.begin());
    reads.leave();
    reads.begin_change();
    assert!(!reads.begin());
    assert!(reads.end_change(false));
}
