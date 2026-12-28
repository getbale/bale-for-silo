//! The meters of a film and the rules of its keys, step by step: what C#'s own tests did with them, whose names the scripts
//! have, and random ones that the C# before Rust answered the same.

use serde_json::{Value, json};

use crate::frames::{DeliveryMeter, Environment, LateFrameTrace};
use crate::playback_input::{HoldScanState, KeyAction, chapter_target, remote_key_action};
use crate::smoothness::{PlaybackStall, SmoothnessEvent, SmoothnessMeter};

/// A step: its name, its arguments and its answer.
struct Step<'a>(&'a [Value]);

impl Step<'_> {
    fn name(&self) -> &str {
        self.0[0].as_str().expect("a name")
    }

    fn answer(&self) -> &Value {
        self.0.last().expect("an answer")
    }

    fn whole(&self, at: usize) -> i64 {
        self.0[at].as_i64().expect("a whole number")
    }

    fn number(&self, at: usize) -> f64 {
        number(&self.0[at])
    }

    fn yes(&self, at: usize) -> bool {
        self.0[at].as_bool().expect("yes or no")
    }

    fn known(&self, at: usize) -> Option<f64> {
        (!self.0[at].is_null()).then(|| self.number(at))
    }
}

/// JSON has no words for those that aren't finite.
fn number(value: &Value) -> f64 {
    value.as_f64().unwrap_or_else(|| match value.as_str() {
        Some("Infinity") => f64::INFINITY,
        Some("-Infinity") => f64::NEG_INFINITY,
        _ => f64::NAN,
    })
}

fn recorded() -> Value {
    let text = include_str!("../tests/fixtures/playback-meters.json");
    serde_json::from_str(text).expect("the recorded scripts")
}

/// Runs every script of a kind: `begin` makes what it is about, `go` does a step and gives its answer.
fn replay<T>(kind: &str, at_least: usize, begin: fn() -> T, go: fn(&mut T, &Step) -> Value) {
    let recorded = recorded();
    let scripts = recorded["scripts"].as_array().expect("scripts").iter();
    let scripts: Vec<_> = scripts.filter(|script| script["kind"] == kind).collect();
    assert!(scripts.len() >= at_least, "{kind}");
    for script in scripts {
        let mut it = begin();
        for (at, step) in script["steps"]
            .as_array()
            .expect("steps")
            .iter()
            .enumerate()
        {
            let step = Step(step.as_array().expect("a step"));
            let answer = go(&mut it, &step);
            assert!(
                is_same(&answer, step.answer()),
                "{} step {at}: {answer} for {}",
                script["test"],
                step.answer()
            );
        }
    }
}

/// A whole number is written without its point.
fn is_same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| is_same(a, b))
        }
        (Value::Number(a), Value::Number(b)) => a.as_f64() == b.as_f64(),
        _ => a == b,
    }
}

fn stall(stall: Option<PlaybackStall>) -> Value {
    stall.map_or(Value::Null, |stall| {
        json!([stall.start_seconds, stall.end_seconds, stall.network])
    })
}

/// By the numbers they were recorded with.
const EVENTS: [SmoothnessEvent; 9] = [
    SmoothnessEvent::Play,
    SmoothnessEvent::Playing,
    SmoothnessEvent::Waiting,
    SmoothnessEvent::BufferingStarted,
    SmoothnessEvent::BufferingEnded,
    SmoothnessEvent::Pause,
    SmoothnessEvent::Seeking,
    SmoothnessEvent::Seeked,
    SmoothnessEvent::Ended,
];

#[test]
fn smoothness_counts_drops_and_stalls_as_it_did() {
    replay(
        "smoothness",
        24,
        SmoothnessMeter::new,
        |meter, step| match step.name() {
            "mount" => stall(meter.begin_mount(step.number(1))),
            "event" => {
                let event = EVENTS[step.whole(1) as usize];
                stall(meter.observe(event, step.number(2), step.yes(3)))
            }
            "dropped" => {
                meter.observe_dropped(step.whole(1) as u64);
                Value::Null
            }
            "position" => {
                meter.observe_position(step.number(1));
                Value::Null
            }
            "network" => {
                meter.note_network_wait(step.yes(1));
                Value::Null
            }
            _ => {
                let read = meter.read(step.number(1), step.known(2));
                json!([
                    read.dropped_frames,
                    (read.has_missed_frames != 0).then_some(read.missed_frames),
                    (read.has_missed_percent != 0).then_some(read.missed_percent),
                    read.stalls,
                    read.stalled_seconds,
                    read.longest_stall_seconds,
                    read.recent_stalls,
                    read.recent_stalled_seconds,
                    read.network_stalls,
                    read.network_stalled_seconds,
                    read.wall_seconds,
                    read.media_seconds,
                    read.active_seconds,
                ])
            }
        },
    );
}

#[test]
fn a_frame_is_late_when_it_was() {
    replay(
        "delivery",
        20,
        || DeliveryMeter::new(false),
        |meter, step| match step.name() {
            "new" => {
                *meter = DeliveryMeter::new(step.yes(1));
                Value::Null
            }
            "seeking" => {
                meter.set_seeking(step.yes(1));
                Value::Null
            }
            "invalidate" => {
                meter.invalidate_timeline();
                Value::Null
            }
            "sample" => {
                let [timestamp, duration, position] = [1, 2, 3].map(|at| step.whole(at));
                json!(meter.observe(
                    timestamp,
                    duration,
                    position,
                    step.yes(4),
                    step.yes(5),
                    step.whole(6)
                ))
            }
            _ => meter
                .read(step.whole(1), step.whole(2))
                .map_or(Value::Null, |read| {
                    let known = |bit: u32, value: f64| (read.flags & bit != 0).then_some(value);
                    json!([
                        read.late_frames,
                        read.recent_late_frames,
                        known(1, read.delivered_ahead_seconds),
                        read.total_frames_delivered,
                        known(2, read.min_delivered_ahead_seconds),
                        known(2, read.median_delivered_ahead_seconds),
                    ])
                }),
        },
    );
}

#[test]
fn late_frames_are_traced_in_the_same_words() {
    replay(
        "trace",
        27,
        LateFrameTrace::default,
        |trace, step| match step.name() {
            "sample" => {
                let [timestamp, duration, position] = [2, 3, 4].map(|at| step.whole(at));
                let (waits, waited) = (step.0[6].as_i64(), step.0[7].as_i64());
                let environment = Environment {
                    now_milliseconds: step.number(1),
                    gc_pause_total_ticks: step.whole(8),
                    demand_waits: waits.unwrap_or_default(),
                    demand_wait_ticks: waited.unwrap_or_default(),
                    gen0: step.whole(9) as i32,
                    gen1: step.whole(10) as i32,
                    gen2: step.whole(11) as i32,
                    flags: u32::from(waits.is_some()) | u32::from(waited.is_some()) << 1,
                };
                trace.sample(
                    step.number(1),
                    timestamp,
                    duration,
                    position,
                    step.yes(5),
                    environment,
                );
                Value::Null
            }
            "reset" => {
                trace.reset();
                Value::Null
            }
            _ => json!(trace.describe()),
        },
    );
}

#[test]
fn a_held_trigger_scans_as_it_did() {
    let begin = || HoldScanState::new(0, 0.0);
    replay("scan", 7, begin, |scan, step| {
        let went = match step.name() {
            "new" => {
                *scan = HoldScanState::new(step.whole(1), step.number(2));
                return Value::Null;
            }
            "press" => {
                scan.press(step.yes(1), step.whole(2));
                None
            }
            "tick" => Some(scan.tick(step.whole(1), step.number(2), step.known(3))),
            _ => Some(scan.release()),
        };
        let target = scan.target;
        match went {
            Some(went) => json!([went, scan.direction, target]),
            None => json!([scan.direction, target]),
        }
    });
}

#[test]
fn every_key_does_what_it_did() {
    let recorded = recorded();
    let keys = recorded["keys"].as_array().expect("keys");
    assert!(keys.len() >= 324);
    for key in -1..256 {
        for flags in 0..16 {
            let [down, first, clean, modifier] = [1, 2, 4, 8].map(|bit| flags & bit != 0);
            let asked = json!([key, down, first, clean, modifier]);
            let known = keys.iter().find(|known| {
                known
                    .as_array()
                    .is_some_and(|known| json!(known[..5]) == asked)
            });
            let expected = known.map_or(KeyAction::None as i64, |known| {
                known[5].as_i64().expect("an action")
            });
            let action = remote_key_action(key, down, first, clean, modifier);
            assert_eq!(action as i64, expected, "{asked}");
        }
    }
}

#[test]
fn a_bumper_goes_to_the_chapter_it_did() {
    for case in recorded()["chapters"].as_array().expect("cases") {
        let starts: Vec<f64> = case[0]
            .as_array()
            .expect("starts")
            .iter()
            .map(number)
            .collect();
        let target = chapter_target(&starts, number(&case[1]), case[2] == json!(true));
        assert!(is_same(&json!(target), &case[3]), "{case}: {target:?}");
    }
}
