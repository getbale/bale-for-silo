//! The intro prompt as Android's IntroAutoSkipControllerTest.kt has it, case for case (the server's
//! docs/design/2026-08-16-intro-skip-mode.md, "Prompt behaviour"), on a clock that is asked. Of its own it has the grace for a
//! stall.

use super::super::*;
use super::utf16;

const INTRO: MarkerRange = MarkerRange::new(30.0, 90.0);

/// A film with the prompt: it seeks where a skip asks it to, as the player does.
struct Film {
    prompt: IntroSkipPrompt,
    position: f64,
    range: MarkerRange,
    mode: IntroSkipMode,
    key: Option<&'static str>,
    activity: PromptActivity,
    controls_up: bool,
    now_ms: i64,
    seeks: Vec<f64>,
}

impl Film {
    fn new(mode: IntroSkipMode, prompt_ms: i64) -> Self {
        Self {
            prompt: IntroSkipPrompt::new(prompt_ms, PAUSE_GRACE_MS),
            position: 0.0,
            range: INTRO,
            mode,
            key: Some("file-1"),
            activity: PromptActivity::Playing,
            controls_up: false,
            now_ms: 0,
            seeks: Vec::new(),
        }
    }

    fn update(&mut self) -> Option<f64> {
        let key = self.key.map(utf16);
        self.prompt.update(PromptFacts {
            position: self.position,
            kind: MarkerKind::Intro,
            range: Some(self.range),
            key_prefix: key.as_deref(),
            mode: self.mode,
            skips_by_itself: false,
            activity: self.activity,
            controls_up: self.controls_up,
            now_ms: self.now_ms,
        })
    }

    /// The pill after a tick: what it is, its time left and whether that runs.
    fn tick(&mut self) -> Option<(IntroPromptKind, i64, bool)> {
        if let Some(target) = self.update() {
            self.seeks.push(target);
            self.position = target;
            self.update();
        }
        let pill = self.prompt.pill()?;
        Some((pill.kind, pill.remaining_ms, pill.running))
    }

    fn at(&mut self, position: f64) -> Option<(IntroPromptKind, i64, bool)> {
        self.position = position;
        self.tick()
    }

    fn after(&mut self, ms: i64) -> Option<(IntroPromptKind, i64, bool)> {
        self.now_ms += ms;
        self.tick()
    }

    fn run(&self) -> i32 {
        self.prompt.pill().expect("a pill").run
    }

    fn progress(&self) -> f64 {
        self.prompt.pill().expect("a pill").progress()
    }
}

fn asking(remaining_ms: i64) -> Option<(IntroPromptKind, i64, bool)> {
    Some((IntroPromptKind::Skip, remaining_ms, true))
}

fn skipped(remaining_ms: i64) -> Option<(IntroPromptKind, i64, bool)> {
    Some((IntroPromptKind::Undo, remaining_ms, true))
}

#[test]
fn never_does_nothing() {
    let mut film = Film::new(IntroSkipMode::Never, 3_000);
    assert_eq!(film.at(35.0), None);
    assert_eq!(film.after(10_000), None);
    assert!(film.seeks.is_empty());
}

#[test]
fn ask_counts_down_and_hides_without_a_decision() {
    let mut film = Film::new(IntroSkipMode::Ask, 3_000);
    assert_eq!(film.tick(), None);
    assert_eq!(film.at(35.0), asking(3_000));
    assert_eq!(film.after(1_000), asking(2_000));
    assert_eq!(film.after(1_000), asking(1_000));
    assert_eq!(film.after(1_000), None);
    assert!(film.seeks.is_empty());
    // In the same intro it doesn't come straight back; out of it and in again it has its full time.
    assert_eq!(film.at(40.0), None);
    assert_eq!(film.at(95.0), None);
    assert_eq!(film.at(32.0), asking(3_000));
}

#[test]
fn it_stands_for_ten_seconds() {
    let mut film = Film::new(IntroSkipMode::Ask, PROMPT_MS);
    film.at(35.0);
    assert_eq!(film.after(9_999), asking(1));
    assert_eq!(film.after(1), None);
}

#[test]
fn an_offer_that_ran_out_returns_with_the_controls() {
    let mut film = Film::new(IntroSkipMode::Ask, 3_000);
    film.at(35.0);
    assert_eq!(film.after(3_000), None);
    film.controls_up = true;
    let returned = film.tick().expect("the pill");
    assert_eq!((returned.0, returned.2), (IntroPromptKind::Returned, false));
    assert_eq!(film.progress(), 0.0);
    // It takes no Back, and stays as long as the controls do, in a pause too.
    assert!(!film.prompt.dismiss());
    film.activity = PromptActivity::Paused;
    assert_eq!(
        film.after(60_000).expect("the pill").0,
        IntroPromptKind::Returned
    );
    film.controls_up = false;
    assert_eq!(film.tick(), None);
    film.controls_up = true;
    film.tick();
    assert_eq!(film.prompt.select(), Some(INTRO.end));
    assert_eq!(film.at(40.0), None);
}

#[test]
fn the_way_back_into_a_skipped_intro_does_not_return_with_the_controls() {
    let mut film = Film::new(IntroSkipMode::Always, 3_000);
    film.controls_up = true;
    assert_eq!(film.at(35.0), skipped(3_000));
    assert_eq!(film.after(3_000), None);
    assert_eq!(film.at(40.0), None);
}

#[test]
fn a_press_or_back_decides_the_intro() {
    let mut film = Film::new(IntroSkipMode::Ask, 5_000);
    assert_eq!(film.at(35.0), asking(5_000));
    assert_eq!(film.prompt.select(), Some(INTRO.end));
    assert_eq!(film.prompt.pill(), None);
    assert_eq!(film.at(INTRO.end), None);
    assert_eq!(film.at(40.0), None);
    assert_eq!(film.after(10_000), None);

    let mut film = Film::new(IntroSkipMode::Ask, 5_000);
    film.at(35.0);
    assert!(film.prompt.dismiss());
    assert_eq!(film.prompt.pill(), None);
    assert!(!film.prompt.dismiss());
    assert_eq!(film.at(40.0), None);
    assert_eq!(film.after(10_000), None);
    assert!(film.seeks.is_empty());
}

#[test]
fn a_pause_holds_the_time_for_both_pills() {
    for (mode, kind) in [
        (IntroSkipMode::Ask, IntroPromptKind::Skip),
        (IntroSkipMode::Always, IntroPromptKind::Undo),
    ] {
        let mut film = Film::new(mode, 5_000);
        film.at(35.0);
        assert_eq!(film.after(2_000), Some((kind, 3_000, true)));
        film.activity = PromptActivity::Paused;
        assert_eq!(film.tick(), Some((kind, 3_000, false)));
        assert_eq!(film.after(10_000), Some((kind, 3_000, false)));
        film.activity = PromptActivity::Playing;
        assert_eq!(film.tick(), Some((kind, 3_000, true)));
        assert_eq!(film.after(1_000), Some((kind, 2_000, true)));
        assert_eq!(film.after(2_000), None);
    }
}

#[test]
fn nothing_is_offered_before_the_film_runs() {
    let mut film = Film::new(IntroSkipMode::Ask, 3_000);
    film.activity = PromptActivity::Paused;
    assert_eq!(film.at(35.0), None);
    assert_eq!(film.after(10_000), None);
    // Nor in a stall (a seek, a reload).
    film.activity = PromptActivity::Stalled;
    assert_eq!(film.after(500), None);
    film.activity = PromptActivity::Playing;
    assert_eq!(film.tick(), asking(3_000));
}

#[test]
fn a_seek_out_of_the_intro_hides_the_offer_without_a_decision() {
    let mut film = Film::new(IntroSkipMode::Ask, 5_000);
    film.at(35.0);
    assert_eq!(film.after(2_000), asking(3_000));
    assert_eq!(film.at(120.0), None);
    assert_eq!(film.after(10_000), None);
    assert!(film.seeks.is_empty());
    assert_eq!(film.at(35.0), asking(5_000));
}

#[test]
fn another_intro_has_its_own_offer() {
    let mut film = Film::new(IntroSkipMode::Ask, 3_000);
    film.at(35.0);
    film.prompt.dismiss();
    assert_eq!(film.tick(), None);
    film.key = Some("file-2");
    assert_eq!(film.tick(), asking(3_000));
    // A later one of the same file too.
    film.prompt.dismiss();
    film.range = MarkerRange::new(600.0, 660.0);
    assert_eq!(film.at(605.0), asking(3_000));
    assert_eq!(film.prompt.select(), Some(660.0));
}

#[test]
fn a_file_without_a_name_has_no_offer() {
    let mut film = Film::new(IntroSkipMode::Ask, 3_000);
    film.key = None;
    assert_eq!(film.at(35.0), None);
    assert_eq!(film.after(10_000), None);
    assert!(film.seeks.is_empty());
}

#[test]
fn always_skips_at_once_and_offers_the_way_back() {
    let mut film = Film::new(IntroSkipMode::Always, 5_000);
    assert_eq!(film.tick(), None);
    assert_eq!(film.at(35.0), skipped(5_000));
    assert_eq!(film.seeks, [INTRO.end]);
    // The way back belongs to the intro, wherever the film is by now.
    assert_eq!(film.at(95.0), skipped(5_000));
    assert_eq!(film.at(140.0), skipped(5_000));
    assert_eq!(film.after(1_000), skipped(4_000));
    // It leads to the intro's start, and then the intro plays.
    assert_eq!(film.prompt.select(), Some(INTRO.start));
    assert_eq!(film.prompt.pill(), None);
    assert_eq!(film.at(INTRO.start), None);
    assert_eq!(film.at(45.0), None);
    assert_eq!(film.after(10_000), None);
    assert_eq!(film.seeks, [INTRO.end]);
}

#[test]
fn the_way_back_goes_with_its_time_or_with_back_and_decides_the_intro() {
    for by_back in [false, true] {
        let mut film = Film::new(IntroSkipMode::Always, 3_000);
        assert_eq!(film.at(35.0), skipped(3_000));
        if by_back {
            assert!(film.prompt.dismiss());
            assert_eq!(film.prompt.pill(), None);
            assert!(!film.prompt.dismiss());
        } else {
            assert_eq!(film.after(3_000), None);
        }
        assert_eq!(film.at(35.0), None);
        assert_eq!(film.after(10_000), None);
        assert_eq!(film.seeks, [INTRO.end]);
    }
}

#[test]
fn the_way_back_into_a_later_intro_outlives_its_own_skip() {
    let mut film = Film::new(IntroSkipMode::Always, 3_000);
    film.range = MarkerRange::new(600.0, 660.0);
    assert_eq!(film.at(605.0), skipped(3_000));
    assert_eq!(film.seeks, [660.0]);
    assert_eq!(film.prompt.select(), Some(600.0));
}

#[test]
fn the_setting_counts_in_the_middle_of_an_intro() {
    let mut film = Film::new(IntroSkipMode::Ask, 5_000);
    assert_eq!(film.at(35.0), asking(5_000));
    film.mode = IntroSkipMode::Never;
    assert_eq!(film.tick(), None);
    assert_eq!(film.after(10_000), None);
    assert!(film.seeks.is_empty());

    let mut film = Film::new(IntroSkipMode::Never, 5_000);
    assert_eq!(film.at(35.0), None);
    film.mode = IntroSkipMode::Ask;
    assert_eq!(film.tick(), asking(5_000));
    film.mode = IntroSkipMode::Always;
    assert_eq!(film.tick(), skipped(5_000));
    assert_eq!(film.seeks, [INTRO.end]);
}

#[test]
fn a_new_play_knows_no_decisions() {
    let mut film = Film::new(IntroSkipMode::Ask, 3_000);
    film.at(35.0);
    film.prompt.dismiss();
    film.prompt.reset();
    assert_eq!(film.prompt.pill(), None);
    assert_eq!(film.at(5.0), None);
    assert_eq!(film.at(40.0), asking(3_000));
}

#[test]
fn without_a_pill_a_press_and_back_do_nothing() {
    let mut film = Film::new(IntroSkipMode::Ask, 3_000);
    film.tick();
    assert_eq!(film.prompt.select(), None);
    assert!(!film.prompt.dismiss());
    assert_eq!(film.prompt.pill(), None);
}

/// The page focuses a new pill once, never for a tick.
#[test]
fn each_offer_has_its_number() {
    let mut film = Film::new(IntroSkipMode::Ask, 5_000);
    film.at(35.0);
    let first = film.run();
    film.after(1_000);
    assert_eq!(film.run(), first);
    film.activity = PromptActivity::Paused;
    film.after(1_000);
    assert_eq!(film.run(), first);
    assert_eq!(film.at(120.0), None);
    film.activity = PromptActivity::Playing;
    film.at(35.0);
    assert!(film.run() > first);
}

/// TvPlayerViewModel.kt PLAYBACK_PAUSE_GRACE_MS.
#[test]
fn a_stall_holds_the_time_only_once_it_lasts() {
    let mut film = Film::new(IntroSkipMode::Ask, 10_000);
    film.at(35.0);
    assert_eq!(film.after(1_000), asking(9_000));
    film.activity = PromptActivity::Stalled;
    assert_eq!(film.after(1_000), asking(8_000));
    film.activity = PromptActivity::Playing;
    assert_eq!(film.after(400), asking(7_600));
    // A long one: the time runs on through the grace and stops with its end.
    film.activity = PromptActivity::Stalled;
    assert_eq!(film.after(1_000), asking(6_600));
    assert_eq!(film.after(1_000), asking(5_600));
    let held = Some((IntroPromptKind::Skip, 5_100, false));
    assert_eq!(film.after(1_000), held);
    assert_eq!(film.after(5_000), held);
    film.activity = PromptActivity::Playing;
    assert_eq!(film.tick(), asking(5_100));
    assert_eq!(film.after(4_500), asking(600));
    assert_eq!(film.after(600), None);
}

#[test]
fn its_fill_begins_empty_and_is_full_as_the_time_ends() {
    let mut film = Film::new(IntroSkipMode::Ask, 4_000);
    film.at(35.0);
    assert_eq!(film.progress(), 0.0);
    film.after(1_000);
    assert_eq!(film.progress(), 0.25);
    film.after(2_000);
    assert_eq!(film.progress(), 0.75);
    assert_eq!(film.after(1_000), None);
}
