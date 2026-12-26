use super::*;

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
fn a_prompt_asks_or_skips_and_offers_an_undo() {
    let file = utf16("file-1");
    let facts = |position, mode, now_ms| PromptFacts {
        position,
        kind: MarkerKind::Intro,
        range: Some(INTRO),
        key_prefix: Some(&file),
        mode,
        skips_by_itself: false,
        activity: PromptActivity::Playing,
        controls_up: false,
        now_ms,
    };
    let mut prompt = IntroSkipPrompt::new(3_000, PAUSE_GRACE_MS);
    assert_eq!(prompt.update(facts(35.0, IntroSkipMode::Ask, 0)), None);
    assert_eq!(prompt.pill().unwrap().remaining_ms, 3_000);
    assert_eq!(prompt.update(facts(36.0, IntroSkipMode::Ask, 3_000)), None);
    assert!(prompt.pill().is_none());
    // Scrubbing out and back in re-offers.
    prompt.update(facts(95.0, IntroSkipMode::Ask, 3_100));
    prompt.update(facts(32.0, IntroSkipMode::Ask, 3_200));
    assert_eq!(prompt.select(), Some(90.0));
    assert!(prompt.pill().is_none());

    // Always mode skips immediately and offers undo.
    prompt.reset();
    let skipped = prompt.update(facts(35.0, IntroSkipMode::Always, 0));
    assert_eq!(skipped, Some(90.0));
    assert_eq!(prompt.pill().unwrap().kind, IntroPromptKind::Undo);
    assert_eq!(prompt.select(), Some(30.0));
}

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
    assert!(ends_playback(3160.0, Some(3160.5)));
    assert!(!ends_playback(3150.0, Some(3160.5)));
    assert!(!ends_playback(f64::NAN, Some(3160.5)));
    assert!(!ends_playback(3160.0, None));
}
