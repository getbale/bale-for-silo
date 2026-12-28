use super::*;

fn season(number: i64, episode_count: i64, is_specials: bool) -> SeasonChoiceInfo {
    SeasonChoiceInfo {
        number,
        episode_count,
        is_specials,
    }
}

#[test]
fn next_in_season_and_first_preserve_tie_order() {
    let eps = [5, 2, 2, 4, 1];
    assert_eq!(first_in_season(&eps), Some(4));
    assert_eq!(next_in_season(&eps, 1), Some(1));
    assert_eq!(next_in_season(&eps, 2), Some(3));
    assert_eq!(next_in_season(&eps, 5), None);
    assert_eq!(first_in_season(&[]), None);
    assert_eq!(next_in_season(&[], 0), None);
}

#[test]
fn next_season_skips_empty_and_specials() {
    let seasons = [
        season(0, 3, true),
        season(1, 0, false),
        season(2, 10, false),
        season(3, 5, true),
        season(5, 8, false),
    ];
    assert_eq!(next_season(&seasons, 0), Some(2));
    assert_eq!(next_season(&seasons, 3), Some(2));
    assert_eq!(next_season(&seasons, 2), Some(5));
    assert_eq!(next_season(&seasons, 5), None);
}

#[test]
fn prompt_clamp_and_crossing_edge_cases() {
    assert_eq!(clamp_prompt_seconds(i64::MIN), 0);
    assert_eq!(clamp_prompt_seconds(0), 0);
    assert_eq!(clamp_prompt_seconds(-1), 0);
    assert_eq!(clamp_prompt_seconds(45), 45);
    assert_eq!(clamp_prompt_seconds(600), PROMPT_MAX_SECONDS);
    assert_eq!(clamp_prompt_seconds(i64::MAX), PROMPT_MAX_SECONDS);

    assert!(!crosses_prompt_point(560.0, 580.0, Some(f64::INFINITY), 30));
    assert!(!crosses_prompt_point(560.0, 580.0, Some(f64::NAN), 30));
    assert!(!crosses_prompt_point(560.0, 580.0, Some(-10.0), 30));
    assert!(crosses_prompt_point(569.9, 570.0, Some(600.0), 30));
    assert!(!crosses_prompt_point(570.0, 571.0, Some(600.0), 30));
}

#[test]
fn a_card_asked_for_counts_down_only_after_the_end() {
    let mut s = UpNextState::new(true);
    assert!(s.show_now());
    assert!(!s.show_now());
    assert_eq!(s.countdown(), None);
    // Crossing after manual show does not start countdown
    assert!(!s.on_position(569.0, 571.0, Some(600.0), Some(560.0), 30, false));
    assert!(s.finished);
    assert_eq!(s.countdown(), None);
    // End still runs 10s countdown
    assert_eq!(s.on_ended(1000), UpNextEnd::Show);
    assert_eq!(s.countdown(), Some(10));
    assert!(!s.tick(6000, 0.0, Some(600.0)));
    assert_eq!(s.countdown(), Some(5));
    assert!(s.tick(11_000, 0.0, Some(600.0)));
    assert_eq!(s.countdown(), Some(0));
}

#[test]
fn off_leaves_at_the_end_and_shows_only_a_card_that_was_asked_for() {
    let mut s = UpNextState::new(false);
    assert!(!s.set_enabled(false));
    assert!(!s.on_position(569.0, 571.0, Some(600.0), Some(560.0), 30, false));
    assert_eq!((s.visible, s.finished), (false, true));
    assert!(s.show_now());
    assert!(!s.set_enabled(false));
    assert_eq!((s.visible, s.countdown()), (true, None));
    assert_eq!(s.on_ended(1000), UpNextEnd::Leave);

    // The setting is read while a card is up: the one before the end, then the one at the end.
    let mut before = UpNextState::new(true);
    assert!(before.on_position(569.0, 571.0, Some(600.0), None, 30, false));
    let mut ended = UpNextState::new(true);
    assert_eq!(ended.on_ended(1000), UpNextEnd::Show);
    for mut card in [before, ended] {
        assert!(!card.set_enabled(true));
        assert!(card.set_enabled(false));
        assert_eq!((card.visible, card.countdown()), (false, None));
        assert!(!card.tick(60_000, 600.0, Some(600.0)));
    }

    // On again before the point: the card comes as usual.
    let mut again = UpNextState::new(true);
    again.set_enabled(false);
    again.set_enabled(true);
    assert!(again.on_position(569.0, 571.0, Some(600.0), None, 30, false));
}

#[test]
fn the_last_special_goes_on_with_the_first_season_and_no_season_with_specials() {
    let seasons = [
        season(0, 5, true),
        season(1, 5, false),
        season(2, 5, false),
        season(4, 5, false),
    ];
    let next = |number| next_season(&seasons, number);
    assert_eq!(
        [next(0), next(1), next(2), next(4)],
        [Some(1), Some(2), Some(4), None]
    );
    assert_eq!(next_season(&seasons[..1], 0), None);
}

// As Android's NextUpPromptTest.kt (e580e1811): an episode of 48:12 whose credits marker starts at 46:31. The marker must
// not move the prompt (silo-android#910).
const EPISODE: f64 = 2892.0;

#[test]
fn the_prompt_point_is_crossed_once_and_only_with_a_known_length() {
    let crosses = |from, to, length, seconds| crosses_prompt_point(from, to, Some(length), seconds);
    assert!(crosses(2861.6, 2862.1, EPISODE, 30));
    assert!(crosses(2881.5, 2882.0, EPISODE, 10));
    assert!(!crosses(2791.0, 2792.0, EPISODE, 30));
    // Already past it.
    assert!(!crosses(2870.0, 2870.5, EPISODE, 30));
    // At the end, which 0 stands for, is not before it.
    assert!(!crosses(2891.0, 2892.0, EPISODE, 0));
    assert!(!crosses(2891.0, 2892.0, EPISODE, -5));
    assert!(!crosses(10.0, 11.0, 0.0, 30));
    assert!(!crosses(10.0, 11.0, f64::NAN, 30));
    assert!(!crosses_prompt_point(10.0, 11.0, None, 30));
}

const END: Option<f64> = Some(600.0);
const CREDITS: Option<f64> = Some(560.0);

#[test]
fn the_prompt_point_raises_a_countdown_that_waits_for_the_end() {
    let mut card = UpNextState::new(true);
    assert!(!card.on_position(500.0, 550.0, END, CREDITS, 30, false));
    // The credits marker does not raise it.
    assert!(!card.on_position(559.0, 561.0, END, CREDITS, 30, false));
    assert!(!card.is_visible());
    assert!(card.on_position(569.0, 571.0, END, CREDITS, 30, false));
    assert_eq!(card.countdown(), Some(29));
    assert!(!card.tick(0, 590.0, END));
    assert_eq!(card.countdown(), Some(10));
    assert!(!card.on_position(571.0, 580.0, END, CREDITS, 30, false));
    assert_eq!(card.on_ended(1000), UpNextEnd::Advance);
}

#[test]
fn an_early_credits_marker_does_not_move_the_prompt() {
    let mut card = UpNextState::new(true);
    let (length, credits) = (Some(EPISODE), Some(2791.0));
    assert!(!card.on_position(2790.5, 2791.5, length, credits, 30, false));
    assert!(!card.is_visible());
    assert!(card.on_position(2861.6, 2862.1, length, credits, 30, false));
    assert_eq!(card.countdown(), Some(30));
}

#[test]
fn a_prompt_at_the_end_waits_for_it_and_counts_ten_seconds_of_the_clock() {
    let mut card = UpNextState::new(true);
    assert!(!card.on_position(599.0, 599.5, END, CREDITS, 0, false));
    assert!(!card.is_visible());
    assert_eq!(card.on_ended(1000), UpNextEnd::Show);
    assert!(card.is_visible() && card.has_video_ended());
    assert_eq!(card.countdown(), Some(10));
    assert!(!card.tick(5000, 0.0, END));
    assert_eq!(card.countdown(), Some(6));
    assert!(card.tick(11_000, 0.0, END));
}

#[test]
fn a_start_or_seek_past_the_prompt_point_does_not_raise_it() {
    let mut card = UpNextState::new(true);
    assert!(!card.on_position(575.0, 576.0, END, CREDITS, 30, false));
    assert!(!card.on_position(100.0, 575.0, END, CREDITS, 30, true));
    assert!(!card.is_visible());
}

fn raised(auto_play: bool) -> UpNextState {
    let mut card = UpNextState::new(auto_play);
    assert!(card.on_position(569.0, 571.0, END, CREDITS, 30, false));
    card
}

#[test]
fn a_dismissed_card_or_auto_play_off_never_goes_on_by_itself() {
    let mut off = raised(false);
    assert_eq!(off.countdown(), None);
    assert_eq!(off.on_ended(0), UpNextEnd::Show);
    assert!(!off.tick(20_000, 600.0, END));

    let mut dismissed = raised(true);
    dismissed.dismiss();
    assert!(!dismissed.is_visible());
    assert!(!dismissed.tick(0, 600.0, END));
    assert_eq!(dismissed.on_ended(0), UpNextEnd::Leave);
    // Asked for after that, it comes at the end again.
    assert!(dismissed.show_now());
    assert_eq!(dismissed.on_ended(0), UpNextEnd::Show);
}

#[test]
fn auto_play_stops_and_starts_the_countdown_of_a_card_that_is_up() {
    let mut early = raised(true);
    assert_eq!(early.countdown(), Some(29));
    early.set_auto_play(false, 0, 575.0, END);
    assert_eq!(early.countdown(), None);
    assert!(!early.tick(0, 599.0, END));
    early.set_auto_play(true, 0, 580.0, END);
    assert_eq!(early.countdown(), Some(20));

    let mut ended = UpNextState::new(false);
    assert_eq!(ended.on_ended(1000), UpNextEnd::Show);
    assert_eq!(ended.countdown(), None);
    ended.set_auto_play(true, 5000, 600.0, END);
    assert_eq!(ended.countdown(), Some(COUNTDOWN_SECONDS));
    assert!(!ended.tick(14_000, 600.0, END));
    assert!(ended.tick(15_000, 600.0, END));

    let mut hidden = UpNextState::new(false);
    hidden.set_auto_play(true, 0, 0.0, END);
    assert!(hidden.auto_play());
    assert_eq!(hidden.countdown(), None);

    // One that the viewer asked for gets no countdown before the end.
    let mut asked = UpNextState::new(true);
    assert!(asked.show_now());
    assert!(!asked.tick(0, 580.0, END));
    asked.set_auto_play(false, 0, 580.0, END);
    asked.set_auto_play(true, 0, 580.0, END);
    assert_eq!(asked.countdown(), None);
}

#[test]
fn an_episode_is_finished_at_its_credits_or_its_end() {
    let end = Some(1000.0);
    // Android e727c9af5: a card asked for before them still lets the credits count. A seek past them does not.
    let mut asked = UpNextState::new(true);
    assert!(asked.show_now());
    asked.on_position(100.0, 200.0, end, Some(900.0), 30, false);
    assert!(!asked.is_finished());
    asked.on_position(800.0, 950.0, end, Some(900.0), 30, true);
    assert!(!asked.is_finished());
    asked.on_position(950.0, 951.0, end, Some(900.0), 30, false);
    assert!(asked.is_finished());

    let mut without_credits = UpNextState::new(true);
    without_credits.on_position(100.0, 200.0, end, None, 30, false);
    assert!(!without_credits.is_finished());
    without_credits.on_ended(0);
    assert!(without_credits.is_finished());

    // The card can come while the story still plays (Android e580e1811).
    let mut early = UpNextState::new(true);
    assert!(early.on_position(969.0, 971.0, end, Some(990.0), 30, false));
    assert!(!early.is_finished());
    early.on_position(989.0, 991.0, end, Some(990.0), 30, false);
    assert!(early.is_finished());
}
