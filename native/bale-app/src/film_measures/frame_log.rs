//! A line of the debug frame log for each picture that reaches Media Foundation (`frame-log on`; docs/player-plan.md, "Frame log"), to
//! find out why a frame was missed. FFmpegInteropX has lines of its own for each picture, with the same `pts` and clock.
//!
//! `t` is the performance counter in milliseconds; `pts`, `dur` and `pos` are units of 100 ns, `lead` is `pts` less `pos` in
//! milliseconds. `-`: there is no such value.

use bale_core::dotnet::format_fixed;
use bale_core::frames::FrameRecord;

/// The kind of a record that is a picture. 2 is the source's start, 3 and 4 a seek's beginning and end.
const PICTURE: u32 = 1;
/// Nobody knew the player's clock yet.
const NO_CLOCK: u32 = 4;

/// The flags: 1 it plays, 2 discontinuous, 4 no clock.
pub fn line(record: &FrameRecord) -> String {
    let is_picture = record.kind == PICTURE;
    let has_clock = is_picture && record.flags & NO_CLOCK == 0;
    let when = |is_there: bool, ticks: i64| {
        if is_there {
            ticks.to_string()
        } else {
            "-".to_owned()
        }
    };
    let time = if record.now_milliseconds.is_finite() {
        format_fixed(record.now_milliseconds, 3)
    } else {
        "-".to_owned()
    };
    let lead = if has_clock {
        milliseconds(record.timestamp.wrapping_sub(record.position))
    } else {
        "-".to_owned()
    };
    format!(
        "frame: t={time} pts={} dur={} pos={} lead={lead} kind={} flags={}",
        when(is_picture, record.timestamp),
        when(is_picture, record.duration),
        when(has_clock, record.position),
        record.kind,
        record.flags
    )
}

/// Units of 100 ns with one decimal, in whole numbers: a half goes away from zero.
fn milliseconds(ticks: i64) -> String {
    let magnitude = ticks.unsigned_abs();
    let tenths = magnitude / 1000 + u64::from(magnitude % 1000 >= 500);
    let sign = if ticks < 0 && tenths != 0 { "-" } else { "" };
    format!("{sign}{}.{}", tenths / 10, tenths % 10)
}

/// For one of the engine's own events, at a position in seconds.
pub fn event_line(milliseconds: f64, kind: u32, position: f64) -> String {
    let (at, name, position) = (clock(milliseconds), event_name(kind), ticks(position));
    format!("frame-event: t={at} kind={name} pos={position}")
}

fn event_name(kind: u32) -> String {
    let name = match kind {
        8 => "play",
        9 => "pause",
        12 => "waiting",
        13 => "playing",
        16 => "seeking",
        17 => "seeked",
        19 => "ended",
        1005 => "bufferingstarted",
        1006 => "bufferingended",
        _ => return kind.to_string(),
    };
    name.to_owned()
}

fn clock(value: f64) -> String {
    if value.is_finite() {
        format!("{value:.3}")
    } else {
        "-".to_owned()
    }
}

/// Seconds as bale_gpu rounds them for its frames.
fn ticks(seconds: f64) -> String {
    let ticks = (seconds * 10_000_000.0).round();
    if ticks.is_finite() && ticks.abs() < 9e18 {
        (ticks as i64).to_string()
    } else {
        "-".to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(kind: u32, flags: u32, at: f64, times: [i64; 3]) -> FrameRecord {
        FrameRecord {
            kind,
            flags,
            now_milliseconds: at,
            timestamp: times[0],
            duration: times[1],
            position: times[2],
        }
    }

    #[test]
    fn a_picture_has_its_times_and_its_lead() {
        for (record, expected) in [
            (
                record(1, 1, 123_456.789_49, [41_708_333, 166_833, 41_541_500]),
                "frame: t=123456.789 pts=41708333 dur=166833 pos=41541500 lead=16.7 kind=1 flags=1",
            ),
            // Late, and discontinuous.
            (
                record(1, 3, 1.0, [10_000_000, 166_833, 10_250_000]),
                "frame: t=1.000 pts=10000000 dur=166833 pos=10250000 lead=-25.0 kind=1 flags=3",
            ),
            // The engine asked for it before it had a clock.
            (
                record(1, NO_CLOCK, 2.5, [417_083, 166_833, 0]),
                "frame: t=2.500 pts=417083 dur=166833 pos=- lead=- kind=1 flags=4",
            ),
            (
                record(1, 0, 2.5, [0; 3]),
                "frame: t=2.500 pts=0 dur=0 pos=0 lead=0.0 kind=1 flags=0",
            ),
            (
                record(1, 1, 1_234_567.890_9, [-20_000, 166_833, 1_234_567]),
                "frame: t=1234567.891 pts=-20000 dur=166833 pos=1234567 lead=-125.5 kind=1 flags=1",
            ),
            (
                record(1, 0, f64::NAN, [0; 3]),
                "frame: t=- pts=0 dur=0 pos=0 lead=0.0 kind=1 flags=0",
            ),
        ] {
            assert_eq!(line(&record), expected);
        }
    }

    #[test]
    fn a_mark_has_only_its_time() {
        for kind in [2, 3, 4] {
            let expected = format!("frame: t=3.250 pts=- dur=- pos=- lead=- kind={kind} flags=0");
            assert_eq!(line(&record(kind, 0, 3.25, [0; 3])), expected);
        }
    }

    #[test]
    fn a_lead_is_rounded_away_from_zero() {
        for (ticks, expected) in [
            (0, "0.0"),
            (10_000, "1.0"),
            (166_833, "16.7"),
            (1499, "0.1"),
            (1500, "0.2"),
            (-1500, "-0.2"),
            (-499, "0.0"),
            (-500, "-0.1"),
            (-400, "0.0"),
            (i64::MAX, "922337203685477.6"),
            (i64::MIN, "-922337203685477.6"),
        ] {
            assert_eq!(milliseconds(ticks), expected);
        }
    }

    #[test]
    fn an_event_has_its_name_and_its_position() {
        for (at, kind, position, expected) in [
            (
                5000.1236,
                12,
                1.25,
                "frame-event: t=5000.124 kind=waiting pos=12500000",
            ),
            (
                5000.1236,
                13,
                4.170_833_3,
                "frame-event: t=5000.124 kind=playing pos=41708333",
            ),
            // The film's opening: nobody knew the position yet.
            (7.0, 9, f64::NAN, "frame-event: t=7.000 kind=pause pos=-"),
            (
                f64::NAN,
                99,
                f64::INFINITY,
                "frame-event: t=- kind=99 pos=-",
            ),
            (
                0.5,
                17,
                -1.5,
                "frame-event: t=0.500 kind=seeked pos=-15000000",
            ),
        ] {
            assert_eq!(event_line(at, kind, position), expected);
        }
        for (kind, name) in [
            (8, "play"),
            (9, "pause"),
            (12, "waiting"),
            (13, "playing"),
            (16, "seeking"),
            (17, "seeked"),
            (19, "ended"),
            (1005, "bufferingstarted"),
            (1006, "bufferingended"),
        ] {
            assert_eq!(event_name(kind), name);
        }
    }
}
