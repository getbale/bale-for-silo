//! What the debug server asks and has done.

use super::visit::*;
use crate::player_face::PlayerFace;

fn rows(count: usize) -> Vec<(String, String)> {
    (0..count)
        .map(|row| (format!("Row {row}"), format!("{row}")))
        .collect()
}

#[test]
fn the_pane_of_figures_comes_goes_and_scrolls() {
    let mut visit = Visit::plays(&film());
    assert!(visit.ask(PlayerFace::toggle_stats_pane));
    // Without a row there is nothing to draw yet.
    assert!(!visit.face.describe_stats_pane().0);
    visit.with(|face, now| face.fill_stats_pane(rows(40), now));
    assert!(visit.screen.shows("Row 0"));
    assert_eq!(
        visit.face.describe_stats_pane(),
        (true, "40 rows, scroll offset 0".to_owned())
    );
    visit.with(|face, now| face.scroll_stats_pane(60.0, now));
    assert!(!visit.screen.shows("Row 0"));
    assert_eq!(
        visit.face.describe_stats_pane().1,
        "40 rows, scroll offset 60"
    );
    // Twenty rows of 34 in a pane of 254.
    visit.with(|face, now| face.scroll_stats_pane(6000.0, now));
    assert_eq!(
        visit.face.describe_stats_pane().1,
        "40 rows, scroll offset 426"
    );
    visit.with(|face, now| face.scroll_stats_pane(-6000.0, now));
    assert!(visit.screen.shows("Row 0"));
    // The same rows again are no change.
    let sent = visit.screen.sent;
    visit.with(|face, now| face.fill_stats_pane(rows(40), now));
    assert_eq!(visit.screen.sent, sent);
    assert!(!visit.ask(PlayerFace::toggle_stats_pane));
    assert!(visit.screen.texts().is_empty());
}

#[test]
fn the_pane_tries_a_layer_again_that_failed() {
    let mut visit = Visit::plays(&film());
    visit.screen.close_for_good();
    visit.tap(ENTER);
    assert!(!visit.ask(PlayerFace::toggle_stats_pane));
    visit.screen.fails = false;
    assert!(visit.ask(PlayerFace::toggle_stats_pane));
    assert!(visit.screen.is_open);
}

#[test]
fn a_layer_that_is_reset_can_fail_and_come_back() {
    let mut visit = Visit::plays(&film());
    visit.tap(ENTER);
    visit.with(PlayerFace::reset_layer);
    assert!(!visit.screen.is_open);
    visit.screen.fails = true;
    visit.take();
    visit.tap(ENTER);
    assert_eq!(
        visit.take_deeds(),
        [
            "log drawing layer could not open",
            "toast This couldn't open"
        ]
    );
}

#[test]
fn both_toasts_can_be_seen_without_their_reason() {
    let mut visit = Visit::plays(&film());
    let now = visit.facts.now_ms;
    visit.face.show_sample_version_notice(now);
    visit.wait(100);
    visit.wait(100);
    assert_eq!(visit.take_deeds(), ["notice Playback version changed"]);
    visit.set(crate::player_face::facts::Facts::NOTICE_SHOWS, false);
    visit.face.show_sample_quality_notice();
    visit.with(|face, now| face.quality_pill(None, now));
    assert_eq!(
        visit.take_deeds(),
        ["toast Quality lowered to stop buffering"]
    );
}
