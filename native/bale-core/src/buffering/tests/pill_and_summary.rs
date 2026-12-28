//! What the vectors don't reach: the pill's timer beside other things, and the figures of a plan's summary.

use super::*;

/// The undo pill shows since 134 s, for ten seconds.
fn lowered_automatically() -> Harness {
    let mut h = long_stall_after_playing(Mode::Always, true, Some(20_000));
    h.advance_to(134_000);
    h.call(|c| c.plan_adopted(ladder_plan("p2", Some(31_600), "auto"), true));
    h.call(Controller::playing);
    h
}

fn waits(h: &mut Harness, from: i64, cause: WaitCause) {
    h.advance_to(from);
    h.call(|c| c.waiting(cause, 0));
}

fn plays(h: &mut Harness, at: i64) {
    h.advance_to(at);
    h.call(Controller::playing);
}

fn ends(h: &mut Harness, at: i64) {
    h.advance_to(at);
    h.call(Controller::plan_ended);
}

fn pills_shown(h: &Harness) -> usize {
    let is_pill = |step: &&(i64, Step)| matches!(step.1, Step::PillShown { .. });
    h.outputs.iter().filter(is_pill).count()
}

#[test]
fn a_pause_stops_the_pills_timer_and_playing_goes_on_with_it() {
    let mut h = long_stall_after_playing(Mode::Ask, true, Some(20_000));
    assert_eq!(h.controller.pill().unwrap().deadline_ms, Some(141_000));
    h.advance_to(136_000);
    h.call(Controller::paused);
    let pill = h.controller.pill().unwrap();
    assert_eq!((pill.deadline_ms, pill.remaining_ms), (None, 5_000));
    h.advance_to(600_000);
    assert_eq!(h.controller.pill().unwrap().kind, PillKind::Prompt);
    h.call(Controller::playing);
    assert_eq!(h.controller.pill().unwrap().deadline_ms, Some(605_000));
    h.advance_to(604_999);
    assert!(h.controller.pill().is_some());
    h.advance_to(605_000);
    assert_eq!(h.controller.pill(), None);
}

#[test]
fn what_covers_the_pill_brings_it_back_with_its_time_left() {
    let mut h = lowered_automatically();
    h.advance_to(139_000);
    h.call(|c| c.set_competing_pill_visible(true));
    assert_eq!(h.controller.pill(), None);
    assert!(h.controller.pill_pending());
    assert!(!h.call(Controller::back), "a hidden pill takes no Back");
    h.advance_to(200_000);
    h.call(|c| c.set_competing_pill_visible(false));
    let pill = h.controller.pill().unwrap();
    assert_eq!(
        (pill.kind, pill.deadline_ms),
        (PillKind::Undo, Some(205_000))
    );
    assert_eq!(pills_shown(&h), 2);
}

#[test]
fn only_a_pill_that_shows_takes_back() {
    let mut h = Harness::new(Mode::Ask, true);
    assert!(!h.call(Controller::back));
    let mut h = long_stall_after_playing(Mode::Ask, true, Some(20_000));
    assert!(h.call(Controller::back));
    assert_eq!(h.controller.pill(), None);
    assert!(!h.call(Controller::back), "the next Back leaves the film");
}

#[test]
fn restoring_clears_the_limit_that_the_server_learnt() {
    let mut h = lowered_automatically();
    h.advance_to(140_000);
    h.call(Controller::select_primary);
    let restore = Replan {
        operation: QUALITY_CHANGE_OPERATION.to_owned(),
        quality_preference: AUTO_QUALITY.to_owned(),
        bandwidth_estimate_kbps: None,
        bandwidth_estimate_source: None,
        learned_limit: Some("clear"),
        observed_throughput_kbps: None,
    };
    assert_eq!(h.replans().last(), Some(&&restore));
    assert_eq!(h.controller.kept_estimate_kbps(), None);
    assert_eq!(h.controller.pill(), None);
}

#[test]
fn never_only_notes_that_it_could_have_helped() {
    let mut h = long_stall_after_playing(Mode::Never, true, Some(20_000));
    plays(&mut h, 140_000);
    ends(&mut h, 150_000);
    let [(_, Step::Summary { summary })] = &h.outputs[..] else {
        panic!("only the summary comes");
    };
    assert_eq!(summary.action, Action::Ignored);
}

#[test]
fn short_waits_and_those_of_the_beginning_are_no_stalls() {
    let mut h = Harness::new(Mode::Always, true);
    h.call(|c| c.plan_adopted(ladder_plan("p1", Some(63_000), "auto"), true));
    h.call(Controller::playing);
    // The first ten seconds of a plan are its own; a stall lasts a second.
    for (from, until) in [(2_000, 9_500), (30_000, 30_999), (40_000, 40_900)] {
        waits(&mut h, from, WaitCause::Network);
        plays(&mut h, until);
    }
    ends(&mut h, 50_000);
    assert!(h.replans().is_empty());
    assert_eq!(h.summaries()[0].stall_count, 0);
}

#[test]
fn a_stall_that_another_source_ends_counts_in_its_own_plan() {
    let mut h = Harness::new(Mode::Always, true);
    h.call(|c| c.plan_adopted(ladder_plan("p1", Some(63_000), "auto"), true));
    h.call(Controller::playing);
    waits(&mut h, 125_000, WaitCause::Network);
    waits(&mut h, 133_000, WaitCause::Reload);
    h.advance_to(134_000);
    h.call(|c| c.plan_adopted(ladder_plan("p2", Some(31_600), "auto"), true));
    h.call(Controller::playing);
    let first = h.summaries()[0];
    assert_eq!((first.stall_count, first.stall_total_ms), (1, 8_000));

    // Its first wait came within two seconds of another source: no stall of its own.
    waits(&mut h, 200_000, WaitCause::Network);
    waits(&mut h, 202_000, WaitCause::Reload);
    plays(&mut h, 203_000);
    ends(&mut h, 210_000);
    let counts: Vec<i32> = h.summaries().iter().map(|s| s.stall_count).collect();
    assert_eq!(counts, [1, 0]);
}

#[test]
fn a_summary_has_the_time_played_the_stalls_and_what_was_done() {
    let mut h = lowered_automatically();
    let first = Summary {
        plan_id: "p1".to_owned(),
        played_ms: 125_000,
        stall_count: 1,
        stall_total_ms: 9_000,
        stall_longest_ms: 9_000,
        delivered_kbps: Some(63_000),
        mode: Mode::Always,
        action: Action::Lowered,
        bandwidth_estimate_kbps: None,
    };
    assert_eq!(h.summaries(), [&first]);

    waits(&mut h, 200_000, WaitCause::Network);
    plays(&mut h, 203_500);
    h.advance_to(260_000);
    h.call(Controller::paused);
    ends(&mut h, 300_000);
    let second = h.summaries()[1];
    assert_eq!(second.plan_id, "p2");
    let played = (200_000 - 134_000) + (260_000 - 203_500);
    assert_eq!(second.played_ms, played);
    assert_eq!((second.stall_count, second.stall_total_ms), (1, 3_500));
    assert_eq!(second.delivered_kbps, Some(31_600));
}

#[test]
fn a_summary_can_be_read_while_the_plan_goes_on() {
    let mut h = Harness::new(Mode::Always, true);
    h.call(|c| c.plan_adopted(ladder_plan("p1", Some(63_000), "auto"), true));
    h.call(Controller::playing);
    waits(&mut h, 50_000, WaitCause::Network);
    h.advance_to(52_000);
    let running = h.call(|c| c.running_summary()).unwrap();
    assert_eq!(running.played_ms, 50_000);
    assert_eq!((running.stall_count, running.stall_total_ms), (1, 2_000));
    assert!(h.summaries().is_empty());
    assert_eq!(h.controller.current_plan_id(), Some("p1"));
}

#[test]
fn a_wait_without_a_network_counts_only_once_there_is_one_again() {
    let mut h = Harness::new(Mode::Always, true);
    h.call(|c| c.plan_adopted(ladder_plan("p1", Some(63_000), "auto"), true));
    h.call(Controller::playing);
    h.advance_to(29_000);
    h.call(|c| c.transport_trouble_changed(true));
    waits(&mut h, 30_000, WaitCause::Network);
    h.advance_to(60_000);
    h.call(|c| c.transport_trouble_changed(false));
    plays(&mut h, 61_000);
    ends(&mut h, 70_000);
    assert!(h.replans().is_empty());
    let summary = h.summaries()[0];
    assert_eq!((summary.stall_count, summary.stall_total_ms), (1, 1_000));
}

#[test]
fn a_seek_before_the_first_picture_is_still_the_starts_wait() {
    let mut s = Signals::new();
    s.plan_adopted();
    let seeking = Snapshot {
        seek_in_flight: true,
        ..BUFFERING
    };
    assert_eq!(calls(&mut s, seeking), [Signal::WaitingNetwork]);
}

#[test]
fn a_film_that_plays_on_without_new_bytes_has_no_outage() {
    let mut s = Signals::new();
    s.plan_adopted();
    let silent = Snapshot {
        upstream_silent: true,
        ..PLAYING
    };
    assert_eq!(calls(&mut s, silent), [Signal::Playing]);
}
