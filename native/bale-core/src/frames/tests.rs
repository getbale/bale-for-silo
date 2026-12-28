//! A film's frames as the player hands them over, together: the meter, the trace of late ones and what was going on then.
//! The meter and the trace alone are in `recorded_scripts.rs`.

use super::*;

const MS: i64 = 10_000;

fn processor() -> FrameProcessor {
    FrameProcessor::new(256, false)
}

/// A frame of 40 ms that comes at `now` while the film is at `position`.
fn frame(now: f64, shown_at: i64, position: i64) -> FrameRecord {
    FrameRecord {
        kind: 1,
        flags: 1,
        now_milliseconds: now,
        timestamp: shown_at * MS,
        duration: 40 * MS,
        position: position * MS,
    }
}

fn event(kind: u32, now: f64) -> FrameRecord {
    FrameRecord {
        kind,
        now_milliseconds: now,
        ..FrameRecord::default()
    }
}

const STARTING: u32 = 2;
const SEEKING: u32 = 3;
const SOUGHT: u32 = 4;

/// What the console was doing at `now`, with the pauses so far.
fn moment(now: f64, paused: i64, collections: i32) -> Environment {
    Environment {
        now_milliseconds: now,
        gc_pause_total_ticks: paused * MS,
        gen0: collections,
        ..Environment::default()
    }
}

/// How many frames came and how many of them late.
fn counted(processor: &mut FrameProcessor, position: i64, now: i64) -> (i64, i64) {
    let read = processor.read(position * MS, now).expect("frames came");
    (read.total_frames_delivered, read.late_frames)
}

fn traces(processor: &FrameProcessor, beginning: &str) {
    let trace = processor.describe_trace();
    assert!(trace.starts_with(beginning), "{beginning}: {trace}");
}

#[test]
fn frames_and_readings_share_a_clock() {
    let mut processor = processor();
    assert_eq!(processor.read(0, 1000), None);
    for (now, shown_at, position) in [(1000.0, 200, 200), (1040.0, 240, 250), (1080.0, 280, 280)] {
        processor.process(&frame(now, shown_at, position));
    }
    let read = processor.read(280 * MS, 1090).unwrap();
    assert_eq!((read.total_frames_delivered, read.late_frames), (3, 1));
    assert_eq!(read.recent_late_frames, 1);
    assert_eq!((read.flags, read.delivered_ahead_seconds), (1, 0.04));
    traces(&processor, "samples=3 late=1");
    assert!(processor.describe_trace().contains("t=40.0 pts=240.0"));
    // Ten seconds on it is no recent one.
    let read = processor.read(280 * MS, 11_040).unwrap();
    assert_eq!((read.recent_late_frames, read.late_frames), (0, 1));
}

#[test]
fn a_start_begins_the_trace_anew_and_keeps_the_films_counts() {
    let mut processor = processor();
    processor.process(&frame(1000.0, 100, 120));
    processor.process(&frame(1040.0, 140, 160));
    processor.process(&event(STARTING, 1080.0));
    traces(&processor, "samples=0 late=0");
    assert_eq!(counted(&mut processor, 200, 1080), (2, 1));
    // How far ahead the frames are is unknown until the next one.
    assert_eq!(processor.read(200 * MS, 1080).unwrap().flags, 0);
    // The first frame after it is never late.
    processor.process(&frame(1120.0, 180, 200));
    assert_eq!(counted(&mut processor, 200, 1120), (3, 1));
    traces(&processor, "samples=1 late=0");
    processor.process(&frame(1160.0, 220, 240));
    assert_eq!(counted(&mut processor, 240, 1160), (4, 2));
    traces(&processor, "samples=2 late=1");
}

#[test]
fn frames_of_a_seek_count_for_nothing() {
    let mut processor = processor();
    processor.process(&frame(1000.0, 100, 120));
    processor.process(&frame(1040.0, 140, 160));
    processor.process(&event(SEEKING, 1050.0));
    processor.process(&frame(1080.0, 180, 200));
    processor.process(&event(STARTING, 1090.0));
    processor.process(&frame(1120.0, 220, 240));
    traces(&processor, "samples=0 late=0");
    assert_eq!(counted(&mut processor, 240, 1120), (2, 1));
    assert_eq!(processor.read(240 * MS, 1120).unwrap().flags, 0);

    processor.process(&event(SOUGHT, 1130.0));
    processor.process(&frame(1160.0, 260, 280));
    traces(&processor, "samples=1 late=0");
    assert_eq!(counted(&mut processor, 280, 1160), (3, 1));
    processor.process(&frame(1200.0, 300, 320));
    assert_eq!(counted(&mut processor, 320, 1200), (4, 2));
    traces(&processor, "samples=2 late=1");
}

#[test]
fn only_a_frame_of_a_film_that_plays_on_can_be_late() {
    // Not playing, playing on, playing after a jump.
    for (flags, late) in [(0, 0), (1, 1), (3, 0)] {
        let mut processor = processor();
        processor.process(&frame(1000.0, 100, 120));
        processor.process(&FrameRecord {
            flags,
            ..frame(1040.0, 140, 160)
        });
        assert_eq!(counted(&mut processor, 160, 1040), (2, late));
    }
}

#[test]
fn a_frame_has_the_last_moment_up_to_50_ms_after_it() {
    let mut history = processor();
    assert_eq!(history.snapshot_for(1000.0), Environment::default());
    for now in [1000.0, 1050.0, 1050.1, 1100.0] {
        history.add_snapshot(moment(now, 0, 0));
    }
    for (frame, expected) in [
        (999.9, 1000.0),
        (1000.0, 1050.0),
        (1000.1, 1050.1),
        (1100.0, 1100.0),
        (5000.0, 1100.0),
    ] {
        let found = history.snapshot_for(frame).now_milliseconds;
        assert_eq!(found, expected, "{frame}");
    }
}

#[test]
fn a_frame_from_before_the_history_has_its_oldest_moment() {
    let mut history = FrameProcessor::new(3, false);
    for now in [1000.0, 1025.0, 1050.0, 1075.0] {
        history.add_snapshot(moment(now, 0, 0));
    }
    for (frame, expected) in [
        (0.0, 1025.0),
        (980.0, 1025.0),
        (1000.0, 1050.0),
        (1025.0, 1075.0),
    ] {
        let found = history.snapshot_for(frame).now_milliseconds;
        assert_eq!(found, expected, "{frame}");
    }
}

/// Two frames, of which the second is late, after two moments that only the second frame tells apart.
fn late_after(first: Environment, second: Environment) -> String {
    let mut processor = processor();
    processor.add_snapshot(first);
    processor.add_snapshot(second);
    processor.process(&frame(1000.0, 0, 10));
    processor.process(&frame(1040.0, 40, 50));
    processor.describe_trace()
}

#[test]
fn a_late_frame_is_blamed_on_what_happened_since_the_one_before() {
    let paused = late_after(moment(1000.0, 0, 0), moment(1060.0, 7, 1));
    assert!(paused.starts_with("samples=2 late=1 stream=0 gc=1 gap=0 other=0"));
    assert!(paused.contains("gc=7.0 g0=1 g1=0 g2=0 class=gc"));

    // Waiting for the film's bytes comes before a pause.
    let waits = |moment: Environment, waits, waited: i64| Environment {
        demand_waits: waits,
        demand_wait_ticks: waited * MS,
        flags: 3,
        ..moment
    };
    let waited = late_after(
        waits(moment(1000.0, 0, 0), 0, 0),
        waits(moment(1060.0, 10, 1), 1, 5),
    );
    assert!(waited.starts_with("samples=2 late=1 stream=1 gc=0"));
    assert!(waited.contains("dw=1/5.0") && waited.contains("class=stream"));
}

#[test]
fn without_moments_nothing_is_blamed() {
    let mut processor = processor();
    processor.process(&frame(1000.0, 0, 10));
    processor.process(&frame(1040.0, 40, 50));
    let trace = processor.describe_trace();
    assert!(trace.contains("dw=- gc=0.0 g0=0 g1=0 g2=0 class=other"));
}

#[test]
fn a_new_trace_keeps_the_counts_and_the_moments() {
    let mut processor = processor();
    processor.add_snapshot(moment(1000.0, 7, 1));
    processor.process(&frame(1000.0, 0, 10));
    processor.process(&frame(1040.0, 40, 50));
    processor.reset_trace();
    traces(&processor, "samples=0 late=0");
    assert_eq!(counted(&mut processor, 50, 1040), (2, 1));
    let kept = processor.snapshot_for(1040.0);
    assert_eq!(kept.gc_pause_total_ticks, 7 * MS);
    processor.process(&frame(1080.0, 80, 90));
    traces(&processor, "samples=1 late=0");
    assert_eq!(counted(&mut processor, 90, 1080), (3, 2));
}
