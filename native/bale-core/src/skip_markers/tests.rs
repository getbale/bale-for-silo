use super::*;

mod intro_prompt;

fn utf16(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

#[test]
fn marker_timeline_resolves_orders_and_queries() {
    let timeline = MarkerTimeline::resolve(
        Some(&[
            (MarkerKind::Credits, 3189.0, 3300.0),
            (MarkerKind::Credits, 50.0, 40.0),
            (MarkerKind::Credits, -5.0, 10.0),
            (MarkerKind::Credits, 2975.5, 3167.4),
            (MarkerKind::Credits, 100.0, f64::INFINITY),
            (MarkerKind::Intro, 30.0, 90.0),
            (MarkerKind::Recap, 0.0, 25.0),
        ]),
        None,
        None,
        None,
        None,
    );
    assert!(!timeline.is_empty());
    assert_eq!(
        timeline.ranges(MarkerKind::Credits),
        &[
            MarkerRange::new(2975.5, 3167.4),
            MarkerRange::new(3189.0, 3300.0)
        ]
    );
    assert_eq!(
        timeline.active(MarkerKind::Credits, 3000.0),
        Some(MarkerRange::new(2975.5, 3167.4))
    );
    assert_eq!(timeline.active(MarkerKind::Credits, 3167.4), None);
    assert_eq!(timeline.active(MarkerKind::Credits, f64::NAN), None);
    assert_eq!(timeline.final_credits_start(), Some(3189.0));
}

#[test]
fn the_field_of_each_kind_counts_only_without_a_list() {
    let (intro, credits) = (
        MarkerRange::new(0.0, 30.0),
        MarkerRange::new(1200.0, 1260.0),
    );
    let resolve =
        |list: Option<&[_]>| MarkerTimeline::resolve(list, Some(intro), Some(credits), None, None);
    let of_fields = resolve(None);
    assert_eq!(of_fields.active(MarkerKind::Intro, 10.0), Some(intro));
    assert_eq!(of_fields.active(MarkerKind::Credits, 1210.0), Some(credits));
    assert_eq!(of_fields.active(MarkerKind::Recap, 10.0), None);
    assert_eq!(of_fields.final_credits_start(), Some(1200.0));
    assert!(resolve(Some(&[])).is_empty());
}

fn of(kind: MarkerKind, ranges: [(f64, f64); 2]) -> MarkerTimeline {
    let list = ranges.map(|(start, end)| (kind, start, end));
    MarkerTimeline::resolve(Some(&list), None, None, None, None)
}

#[test]
fn a_scene_between_two_credits_belongs_to_neither() {
    let credits = of(MarkerKind::Credits, [(2975.5, 3167.4), (3189.0, 3300.0)]);
    let active = |position| credits.active(MarkerKind::Credits, position);
    assert_eq!(active(2975.4), None);
    assert_eq!(active(3180.0), None);
    for position in [3189.0, 3250.0] {
        assert_eq!(active(position), Some(MarkerRange::new(3189.0, 3300.0)));
    }
    // Two that all but touch are one.
    let touching = of(MarkerKind::Credits, [(1200.0, 1250.0), (1250.5, 1300.0)]);
    assert_eq!(touching.final_credits_start(), Some(1200.0));
    assert_eq!(MarkerTimeline::empty().final_credits_start(), None);
}

#[test]
fn an_intro_counts_until_the_next_one_starts() {
    let intros = of(MarkerKind::Intro, [(600.0, 660.0), (30.0, 90.0)]);
    let at = |position| {
        let range = intros.occurrence_at(MarkerKind::Intro, position);
        range.map(|range| range.start)
    };
    // Before any, the first: the way back into a skipped intro stays when the viewer goes back past its start.
    for position in [10.0, 40.0, 90.0, 300.0] {
        assert_eq!(at(position), Some(30.0), "{position}");
    }
    assert_eq!(at(600.0), Some(600.0));
    let none = MarkerTimeline::empty();
    assert_eq!(none.occurrence_at(MarkerKind::Intro, 10.0), None);
}

const INTRO: MarkerRange = MarkerRange::new(30.0, 90.0);

fn episode() -> MarkerTimeline {
    MarkerTimeline::resolve(
        Some(&[
            (MarkerKind::Recap, 0.0, 25.0),
            (MarkerKind::Intro, INTRO.start, INTRO.end),
            (MarkerKind::Credits, 2975.0, 3160.0),
            (MarkerKind::Credits, 3189.0, 3300.0),
        ]),
        None,
        None,
        None,
        None,
    )
}

/// One playing file with a clock: `at` is a tick.
struct Player {
    markers: MarkerTimeline,
    file: Vec<u16>,
    mode: IntroSkipMode,
    auto_skip_credits: bool,
    activity: PromptActivity,
    presented: bool,
    loading: bool,
    covered: bool,
    controls_up: bool,
    skips: PlaybackSkipMarkers,
}

impl Player {
    fn new(markers: MarkerTimeline) -> Self {
        Self {
            markers,
            file: utf16("file-1"),
            mode: IntroSkipMode::Ask,
            auto_skip_credits: false,
            activity: PromptActivity::Playing,
            presented: true,
            loading: false,
            covered: false,
            controls_up: false,
            skips: PlaybackSkipMarkers::new(PROMPT_MS, PAUSE_GRACE_MS),
        }
    }

    fn at(&mut self, now_ms: i64, position: f64) -> Option<SkipMarkerSeek> {
        self.skips.update(&SkipFacts {
            markers: &self.markers,
            position,
            file_key: Some(&self.file),
            mode: self.mode,
            auto_skip_credits: self.auto_skip_credits,
            activity: self.activity,
            presented: self.presented,
            loading: self.loading,
            covered: self.covered,
            controls_up: self.controls_up,
            now_ms,
        })
    }

    /// The pill's kind and whether it is timed, after a tick that skips nothing.
    fn shows(&mut self, now_ms: i64, position: f64) -> Option<(SkipPillKind, bool)> {
        assert_eq!(self.at(now_ms, position), None);
        let pill = self.skips.pill()?;
        assert_eq!(pill.takes_focus, pill.timed);
        assert!(pill.timed || pill.progress == 0.0);
        Some((pill.kind, pill.timed))
    }

    fn select(&mut self, position: f64) -> Option<f64> {
        let seek = self.skips.select(position)?;
        assert!(!seek.automatic);
        Some(seek.target)
    }
}

const RECAP: Option<(SkipPillKind, bool)> = Some((SkipPillKind::SkipRecap, true));
const RECAP_UNTIMED: Option<(SkipPillKind, bool)> = Some((SkipPillKind::SkipRecap, false));
const CREDITS: Option<(SkipPillKind, bool)> = Some((SkipPillKind::SkipCredits, true));
const SKIP_INTRO: Option<(SkipPillKind, bool)> = Some((SkipPillKind::SkipIntro, true));

#[test]
fn recap_and_credits_are_timed_pills_that_one_press_skips() {
    let mut p = Player::new(episode());
    assert_eq!(p.shows(0, 10.0), RECAP);
    assert_eq!(p.select(10.1), Some(25.0));
    // Decided: going back into it offers nothing.
    assert_eq!(p.shows(100, 12.0), None);
    assert_eq!(p.shows(60_000, 3000.0), CREDITS);
    p.at(65_000, 3005.0);
    assert_eq!(p.skips.pill().unwrap().progress, 0.5);
    // Each occurrence is its own, and skips to its own end, never over the scene between them.
    assert_eq!(p.select(3005.0), Some(3160.0));
    assert_eq!(p.shows(66_000, 3170.0), None);
    assert_eq!(p.shows(67_000, 3200.0), CREDITS);
    assert_eq!(p.select(3200.0), Some(3300.0));
}

#[test]
fn a_timer_that_runs_out_decides_nothing() {
    let mut p = Player::new(episode());
    assert_eq!(p.shows(0, 5.0), RECAP);
    assert_eq!(p.shows(9_999, 15.0), RECAP);
    assert_eq!(p.shows(10_000, 15.0), None);
    assert_eq!(p.shows(12_000, 17.0), None);
    assert_eq!(p.select(17.0), None);
    // Out of the recap and back in: offered again with a full timer.
    assert_eq!(p.shows(13_000, 26.0), None);
    assert_eq!(p.shows(14_000, 3.0), RECAP);
    assert_eq!(p.shows(23_999, 13.0), RECAP);
    assert_eq!(p.shows(24_000, 13.0), None);
}

#[test]
fn an_offer_that_ran_out_returns_untimed_with_the_controls() {
    let mut p = Player::new(episode());
    p.at(0, 5.0);
    assert_eq!(p.shows(10_000, 15.0), None);
    p.controls_up = true;
    assert_eq!(p.shows(11_000, 16.0), RECAP_UNTIMED);
    // It takes no Back, and stays as long as the controls do.
    assert!(!p.skips.dismiss());
    assert_eq!(p.shows(60_000, 17.0), RECAP_UNTIMED);
    p.controls_up = false;
    assert_eq!(p.shows(61_000, 18.0), None);
    p.controls_up = true;
    assert_eq!(p.shows(62_000, 19.0), RECAP_UNTIMED);
    assert_eq!(p.select(19.0), Some(25.0));
    assert_eq!(p.shows(63_000, 20.0), None);
    // With the controls up already, the pill stays and only loses its timer. The intro does the same.
    assert_eq!(p.shows(70_000, 40.0), SKIP_INTRO);
    assert_eq!(
        p.shows(80_000, 50.0),
        Some((SkipPillKind::SkipIntro, false))
    );
    assert_eq!(p.select(50.0), Some(90.0));
}

#[test]
fn a_returned_pill_does_not_follow_a_paused_seek_into_another_range() {
    let mut p = Player::new(episode());
    p.controls_up = true;
    p.at(0, 5.0);
    assert_eq!(p.shows(10_000, 15.0), RECAP_UNTIMED);
    p.activity = PromptActivity::Paused;
    assert_eq!(p.shows(11_000, 3000.0), None);
    assert_eq!(p.select(3000.0), None);
    p.activity = PromptActivity::Playing;
    assert_eq!(p.shows(12_000, 3000.0), CREDITS);
    assert_eq!(p.select(3000.0), Some(3160.0));
}

#[test]
fn back_takes_down_only_the_timed_pill_and_decides_its_range() {
    let mut p = Player::new(episode());
    p.at(0, 3000.0);
    assert!(p.skips.dismiss());
    assert!(!p.skips.dismiss());
    assert_eq!(p.shows(100, 3001.0), None);
    p.controls_up = true;
    assert_eq!(p.shows(200, 3002.0), None);
    p.skips.reset();
    assert_eq!(p.shows(300, 3003.0), CREDITS);
}

#[test]
fn a_pause_freezes_the_timer_and_nothing_starts_without_playback() {
    let mut p = Player::new(episode());
    p.activity = PromptActivity::Paused;
    assert_eq!(p.shows(0, 5.0), None);
    p.activity = PromptActivity::Playing;
    assert_eq!(p.shows(1_000, 5.0), RECAP);
    p.activity = PromptActivity::Paused;
    assert_eq!(p.shows(5_000, 9.0), RECAP);
    assert_eq!(p.shows(60_000, 9.0), RECAP);
    p.activity = PromptActivity::Playing;
    assert_eq!(p.shows(61_000, 9.0), RECAP);
    assert_eq!(p.shows(66_999, 15.0), RECAP);
    assert_eq!(p.shows(67_000, 15.0), None);
}

#[test]
fn recap_and_credits_wait_behind_the_intro_pill_and_up_next() {
    let markers = MarkerTimeline::resolve(
        Some(&[
            (MarkerKind::Intro, 0.0, 60.0),
            (MarkerKind::Recap, 10.0, 40.0),
        ]),
        None,
        None,
        None,
        None,
    );
    let mut p = Player::new(markers);
    assert_eq!(p.shows(0, 15.0), SKIP_INTRO);
    assert_eq!(p.shows(9_000, 24.0), SKIP_INTRO);
    assert!(p.skips.dismiss());
    // It waited, so its timer starts in full when it first shows.
    assert_eq!(p.shows(9_100, 24.0), RECAP);
    assert_eq!(p.skips.pill().unwrap().progress, 0.0);
    // Up Next holds the time it had.
    p.at(13_100, 28.0);
    p.covered = true;
    p.at(13_100, 28.0);
    p.at(50_000, 32.0);
    assert_eq!(p.skips.pill().unwrap().progress, 0.4);
    p.covered = false;
    p.at(51_000, 33.0);
    assert_eq!(p.shows(56_999, 38.0), RECAP);
    assert_eq!(p.shows(57_000, 39.0), None);
}

#[test]
fn a_reload_hides_the_recap_pill_and_an_unpresented_mount_offers_nothing() {
    let mut p = Player::new(episode());
    p.presented = false;
    assert_eq!(p.shows(0, 5.0), None);
    p.presented = true;
    assert_eq!(p.shows(100, 5.0), RECAP);
    (p.presented, p.loading) = (false, true);
    assert_eq!(p.shows(200, 5.0), None);
    assert_eq!(p.select(5.0), None);
    assert!(!p.skips.dismiss());
    (p.presented, p.loading) = (true, false);
    assert_eq!(p.shows(300, 5.0), RECAP);
}

#[test]
fn a_recap_and_credits_with_the_same_bounds_are_decided_separately() {
    let both = |kind| MarkerTimeline::resolve(Some(&[(kind, 10.0, 40.0)]), None, None, None, None);
    let mut p = Player::new(both(MarkerKind::Recap));
    p.at(0, 15.0);
    assert_eq!(p.select(15.0), Some(40.0));
    p.markers = both(MarkerKind::Credits);
    assert_eq!(p.shows(100, 15.0), CREDITS);
}

#[test]
fn credits_that_ended_since_the_last_tick_give_nothing() {
    let mut p = Player::new(episode());
    assert_eq!(p.shows(0, 3159.9), CREDITS);
    assert_eq!(p.select(3160.1), None);
}

#[test]
fn skip_credits_on_skips_each_occurrence_once_while_it_plays() {
    let mut p = Player::new(episode());
    p.auto_skip_credits = true;
    let skip = |target| {
        Some(SkipMarkerSeek {
            target,
            kind: SkipPillKind::SkipCredits,
            automatic: true,
        })
    };
    p.activity = PromptActivity::Paused;
    assert_eq!(p.shows(0, 2980.0), None);
    p.activity = PromptActivity::Stalled;
    assert_eq!(p.shows(100, 2980.0), None);
    p.activity = PromptActivity::Playing;
    assert_eq!(p.at(200, 2980.0), skip(3160.0));
    assert_eq!(p.skips.pill(), None);
    // The viewer went back to watch them: they play.
    assert_eq!(p.shows(300, 3000.0), None);
    assert_eq!(p.at(400, 3190.0), skip(3300.0));
    // A recap still asks.
    assert_eq!(p.shows(500, 5.0), RECAP);
    // One the viewer skipped by hand isn't skipped again either.
    let mut p = Player::new(episode());
    p.at(0, 3000.0);
    assert_eq!(p.select(3000.0), Some(3160.0));
    p.auto_skip_credits = true;
    assert_eq!(p.shows(100, 3001.0), None);
}

#[test]
fn a_skip_near_the_end_of_the_file_ends_playback() {
    // Closing credits that run to the end of the file, and what is within a second of it or past it.
    for target in [2652.0, 2651.4, 2651.0, 2700.0, f64::INFINITY] {
        assert!(ends_playback(target, Some(2652.0)), "{target}");
    }
    // Anything earlier still plays: a scene after the credits.
    for target in [2650.9, 2600.0, 0.0, f64::NAN] {
        assert!(!ends_playback(target, Some(2652.0)), "{target}");
    }
    for unknown in [
        None,
        Some(0.0),
        Some(-5.0),
        Some(f64::NAN),
        Some(f64::INFINITY),
    ] {
        assert!(!ends_playback(2652.0, unknown), "{unknown:?}");
    }
}

/// A seek in some streams opens the film anew: it is not on the screen for a moment.
#[test]
fn the_way_back_into_the_intro_outlives_the_reload_of_its_own_skip() {
    let mut p = Player::new(episode());
    p.mode = IntroSkipMode::Always;
    let skip = p.at(0, 35.0).expect("a skip");
    assert_eq!(
        (skip.target, skip.kind, skip.automatic),
        (90.0, SkipPillKind::SkipIntro, true)
    );
    (p.activity, p.presented, p.loading) = (PromptActivity::Stalled, false, true);
    let way_back = Some((SkipPillKind::WatchIntro, true));
    assert_eq!(p.shows(500, 90.0), way_back);
    // The stream begins a little earlier than it was asked to.
    (p.activity, p.presented, p.loading) = (PromptActivity::Playing, true, false);
    assert_eq!(p.shows(1_000, 84.0), way_back);
    let back = p.skips.select(92.0).expect("the way back");
    assert_eq!(
        (back.target, back.kind, back.automatic),
        (30.0, SkipPillKind::WatchIntro, false)
    );
    assert_eq!(p.shows(2_000, 35.0), None);
}

#[test]
fn nothing_skips_before_the_film_is_on_the_screen() {
    let mut p = Player::new(episode());
    (p.mode, p.auto_skip_credits, p.presented) = (IntroSkipMode::Always, true, false);
    assert_eq!(p.shows(0, 35.0), None);
    assert_eq!(p.shows(0, 3000.0), None);
    p.presented = true;
    assert!(p.at(0, 35.0).is_some());
}

#[test]
fn recap_and_credits_ask_whatever_the_setting_for_intros_is() {
    for mode in [
        IntroSkipMode::Never,
        IntroSkipMode::Ask,
        IntroSkipMode::Always,
    ] {
        let mut p = Player::new(episode());
        p.mode = mode;
        assert_eq!(p.shows(0, 10.0), RECAP);
        assert_eq!(p.shows(1_000, 3000.0), CREDITS);
        assert_eq!(p.select(3000.0), Some(3160.0));
    }
}

#[test]
fn credits_that_begin_under_up_next_make_their_offer_once_it_is_gone() {
    let mut p = Player::new(episode());
    p.covered = true;
    assert_eq!(p.shows(0, 3000.0), None);
    p.covered = false;
    assert_eq!(p.shows(30_000, 3030.0), CREDITS);
    assert_eq!(p.skips.pill().unwrap().progress, 0.0);
}

#[test]
fn a_file_without_a_name_offers_nothing() {
    let mut p = Player::new(episode());
    assert_eq!(p.shows(0, 10.0), RECAP);
    let update = p.skips.update(&SkipFacts {
        markers: &p.markers,
        position: 11.0,
        file_key: None,
        mode: p.mode,
        auto_skip_credits: false,
        activity: p.activity,
        presented: true,
        loading: false,
        covered: false,
        controls_up: false,
        now_ms: 100,
    });
    assert_eq!((update, p.skips.pill()), (None, None));
}
