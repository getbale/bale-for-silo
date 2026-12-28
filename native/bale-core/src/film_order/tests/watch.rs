use crate::film_order::watch::*;
use crate::smoothness::SmoothnessMeter;

const PAUSED: u32 = 1;
const ENDED: u32 = 2;
const FAILED: u32 = 4;
const SEEKING: u32 = 8;
const WAITING: u32 = 16;

struct Screen {
    watch: Watch,
    meter: SmoothnessMeter,
    state: EngineState,
}

impl Screen {
    /// A film of 100 seconds that stands paused.
    fn new() -> Self {
        let state = EngineState {
            duration: 100.0,
            flags: PAUSED,
            ..EngineState::default()
        };
        let mut meter = SmoothnessMeter::new();
        meter.begin_mount(0.0);
        let mut screen = Self {
            watch: Watch::default(),
            meter,
            state,
        };
        assert_eq!(screen.looks(0), [Change::Runs(Runs::Paused)]);
        screen
    }

    fn looks(&mut self, ms: i64) -> Vec<Change> {
        self.hears(ms, &[], 0).0
    }

    /// The state changes to `flags` at `position`.
    fn is_at(&mut self, ms: i64, position: f64, flags: u32) -> Vec<Change> {
        self.state.position = position;
        self.state.flags = flags;
        self.looks(ms)
    }

    fn hears(&mut self, ms: i64, events: &[EngineEvent], lost: u32) -> (Vec<Change>, usize) {
        let told = Told {
            events,
            // The engine's clock began 50 seconds before the meter's.
            seconds: 50.0 + seconds(ms),
            lost,
            waits_for_network: false,
        };
        let mut stalls = 0;
        let (state, meter) = (self.state, &mut self.meter);
        let changes = self
            .watch
            .look(state, told, now(ms), meter, |_| stalls += 1);
        (changes, stalls)
    }

    /// A command of the viewer's, as the worker carries it out.
    fn seeks(&mut self, ms: i64) -> Vec<Change> {
        self.watch.begins_seek();
        let changes = self.looks(ms);
        self.watch.seeks(now(ms), &mut self.meter);
        changes
    }
}

fn seconds(ms: i64) -> f64 {
    ms as f64 / 1_000.0
}

fn now(ms: i64) -> Now {
    Now {
        seconds: seconds(ms),
        ms,
    }
}

fn event(ms: i64, kind: u32) -> EngineEvent {
    EngineEvent {
        seconds: 50.0 + seconds(ms),
        kind,
        ..EngineEvent::default()
    }
}

#[test]
fn each_change_is_told_once() {
    let mut screen = Screen::new();
    (screen.state.width, screen.state.height) = (3840, 2160);
    assert_eq!(screen.looks(100), [Change::PictureSize]);
    assert_eq!(screen.looks(200), []);
    assert_eq!(screen.is_at(300, 0.0, 0), [Change::Runs(Runs::Playing)]);
    assert_eq!(screen.is_at(400, 0.1, 0), []);
    let waits = [Change::WaitBegan, Change::Runs(Runs::Buffering)];
    assert_eq!(screen.is_at(500, 0.2, WAITING), waits);
    assert_eq!(screen.is_at(600, 0.2, WAITING), []);
    let goes_on = [Change::WaitEnded, Change::Runs(Runs::Playing)];
    assert_eq!(screen.is_at(700, 0.3, 0), goes_on);
    // Paused counts for more than waiting.
    let pauses = [Change::WaitBegan, Change::Runs(Runs::Paused)];
    assert_eq!(screen.is_at(800, 0.3, WAITING | PAUSED), pauses);
}

#[test]
fn a_film_ends_again_after_a_seek_back() {
    let mut screen = Screen::new();
    screen.is_at(100, 99.9, 0);
    assert_eq!(screen.is_at(200, 100.0, ENDED), [Change::Ended]);
    assert_eq!(screen.is_at(300, 100.0, ENDED), []);
    assert_eq!(screen.is_at(400, 90.0, 0), []);
    assert_eq!(screen.is_at(500, 100.0, ENDED), [Change::Ended]);
}

#[test]
fn a_film_fails_once_and_doesnt_end_then() {
    let mut screen = Screen::new();
    screen.is_at(100, 1.0, 0);
    assert_eq!(screen.is_at(200, 1.0, FAILED | ENDED), [Change::Failed]);
    let later = screen.is_at(300, 1.0, FAILED);
    assert!(!later.contains(&Change::Failed));
}

#[test]
fn a_seek_lands_when_the_engine_has_stopped_seeking() {
    let mut screen = Screen::new();
    screen.is_at(900, 10.0, 0);
    // As always: the look before the engine hears of the seek takes one from long ago for landed.
    assert_eq!(screen.seeks(1_000), [Change::SeekLanded]);
    // Soon after another one it doesn't.
    assert_eq!(screen.seeks(1_300), []);
    assert_eq!(
        screen.is_at(1_350, 60.0, SEEKING),
        [Change::Runs(Runs::Buffering)]
    );
    assert_eq!(screen.is_at(3_000, 60.0, SEEKING), []);
    let landed = [Change::SeekLanded, Change::Runs(Runs::Playing)];
    assert_eq!(screen.is_at(3_100, 60.1, 0), landed);
}

#[test]
fn a_seek_that_was_over_before_anyone_looked_lands_too() {
    let mut screen = Screen::new();
    screen.is_at(900, 10.0, 0);
    screen.seeks(1_000);
    screen.seeks(1_100);
    assert_eq!(screen.is_at(1_500, 60.1, 0), []);
    assert_eq!(screen.is_at(1_501, 60.2, 0), [Change::SeekLanded]);
}

#[test]
fn a_refused_seek_never_lands() {
    let mut screen = Screen::new();
    screen.is_at(900, 10.0, 0);
    screen.seeks(1_000);
    screen.seeks(1_100);
    screen.watch.seek_failed(now(1_100), &mut screen.meter);
    assert_eq!(screen.is_at(2_000, 11.0, 0), []);
}

#[test]
fn a_seek_goes_only_where_the_film_isnt() {
    assert_eq!(Watch::goes(60.0, 59.6), Goes::Nowhere);
    assert_eq!(Watch::goes(60.0, 59.5), Goes::To(60.0));
    assert_eq!(Watch::goes(-3.0, 10.0), Goes::To(0.0));
    assert_eq!(Watch::goes(-3.0, 0.2), Goes::Nowhere);
}

#[test]
fn a_clock_that_stands_still_for_a_second_is_a_wait() {
    let mut screen = Screen::new();
    screen.is_at(0, 78.2, 0);
    assert_eq!(screen.is_at(900, 78.2, 0), []);
    let stops = [
        Change::ClockStopped(true),
        Change::WaitBegan,
        Change::Runs(Runs::Buffering),
    ];
    assert_eq!(screen.is_at(1_000, 78.2, 0), stops);
    assert_eq!(screen.is_at(90_000, 78.2, 0), []);
    let goes_on = [
        Change::ClockStopped(false),
        Change::WaitEnded,
        Change::Runs(Runs::Playing),
    ];
    assert_eq!(screen.is_at(90_100, 78.3, 0), goes_on);
    assert_eq!(screen.is_at(90_900, 78.3, 0), []);
}

#[test]
fn a_pause_or_a_seek_starts_the_second_over() {
    for flags in [PAUSED, SEEKING, WAITING, ENDED] {
        let mut screen = Screen::new();
        screen.is_at(0, 10.0, 0);
        screen.is_at(5_000, 10.0, flags);
        let stands = |changes: Vec<Change>| changes.contains(&Change::ClockStopped(true));
        assert!(!stands(screen.is_at(5_500, 10.0, 0)));
        assert!(!stands(screen.is_at(5_900, 10.0, 0)));
        assert!(stands(screen.is_at(6_000, 10.0, 0)), "{flags}");
    }
}

#[test]
fn a_clock_that_stops_at_the_end_is_the_end_coming() {
    let mut screen = Screen::new();
    screen.is_at(7_000, 99.5, 0);
    assert_eq!(screen.is_at(20_000, 99.5, 0), []);
    // A length that isn't known has no end to wait for.
    screen.state.duration = f64::NAN;
    screen.is_at(30_000, 5.0, 0);
    let stops = screen.is_at(31_000, 5.0, 0);
    assert!(stops.contains(&Change::ClockStopped(true)));
}

/// Waiting (12) and playing (13) between two looks.
#[test]
fn a_stall_that_nobody_saw_is_counted() {
    let mut screen = Screen::new();
    screen.is_at(1_000, 10.0, 0);
    screen.hears(1_100, &[event(1_050, 13)], 0);
    screen.state.position = 11.0;
    let (_, stalls) = screen.hears(2_000, &[event(1_500, 12), event(1_900, 13)], 0);
    assert_eq!(stalls, 1);
}

#[test]
fn lost_events_are_told() {
    let mut screen = Screen::new();
    assert_eq!(screen.hears(100, &[], 3).0, [Change::LostEvents(3)]);
    assert_eq!(screen.hears(200, &[], 3).0, []);
}
