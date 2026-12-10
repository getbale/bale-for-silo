//! Debug readout of the image subtitle events pushed to a bound overlay (DEBUG_SERVER
//! `GET /suboverlay?action=events`): a bounded ring of the last [`CAPACITY`] events since the last
//! bind, with running totals. Only the `debug-probes` feature builds it; release DLLs record nothing.

use std::collections::VecDeque;
use std::fmt::Write as _;
use std::sync::{Mutex, PoisonError};

use super::bitmap::Event;

/// Events kept; older ones are dropped first.
pub const CAPACITY: usize = 500;
/// Rectangles kept per event (DVD and PGS events carry one or two).
const MAX_RECTS: usize = 8;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Entry {
    number: u64,
    start_ms: i64,
    end_ms: Option<i64>,
    canvas: Option<(u32, u32)>,
    video: Option<(u32, u32)>,
    rects: Vec<(i32, i32, u32, u32, bool)>,
    rect_count: usize,
    hr: i32,
}

#[derive(Debug, Default)]
pub struct EventLog {
    token: u64,
    received: u64,
    clears: u64,
    refused: u64,
    entries: VecDeque<Entry>,
}

impl EventLog {
    pub const fn new() -> Self {
        EventLog {
            token: 0,
            received: 0,
            clears: 0,
            refused: 0,
            entries: VecDeque::new(),
        }
    }

    /// A new binding starts an empty log.
    pub fn bind(&mut self, token: u64) {
        *self = EventLog {
            token,
            ..EventLog::new()
        };
    }

    /// Records one event as received, with the sink's answer.
    pub fn record(&mut self, event: &Event, hr: i32) {
        self.received += 1;
        if event.rects.is_empty() {
            self.clears += 1;
        }
        if hr < 0 {
            self.refused += 1;
        }
        if self.entries.len() == CAPACITY {
            self.entries.pop_front();
        }
        self.entries.push_back(Entry {
            number: self.received,
            start_ms: event.start_ms,
            end_ms: event.end_ms,
            canvas: event.canvas,
            video: event.video,
            rects: event
                .rects
                .iter()
                .take(MAX_RECTS)
                .map(|r| (r.x, r.y, r.w, r.h, r.forced))
                .collect(),
            rect_count: event.rects.len(),
            hr,
        });
    }

    /// The totals line, then the last `count` (1..=CAPACITY) events, oldest first, one per line.
    pub fn report(&self, count: usize) -> String {
        let mut text = String::new();
        let _ = writeln!(
            text,
            "bitmap events: token={} received={} clears={} refused={} kept={} (cap {CAPACITY})",
            self.token,
            self.received,
            self.clears,
            self.refused,
            self.entries.len()
        );
        let skip = self.entries.len().saturating_sub(count.clamp(1, CAPACITY));
        for entry in self.entries.iter().skip(skip) {
            let _ = write!(
                text,
                "#{} start={} end=",
                entry.number,
                seconds(entry.start_ms)
            );
            match entry.end_ms {
                Some(end) => text.push_str(&seconds(end)),
                None => text.push_str("open"),
            }
            let _ = write!(
                text,
                " canvas={} video={}",
                size(entry.canvas),
                size(entry.video)
            );
            if entry.rect_count == 0 {
                text.push_str(" clear");
            } else {
                let _ = write!(text, " rects={}", entry.rect_count);
                for &(x, y, w, h, forced) in &entry.rects {
                    let _ = write!(
                        text,
                        " [{x},{y} {w}x{h}{}]",
                        if forced { " forced" } else { "" }
                    );
                }
                if entry.rect_count > entry.rects.len() {
                    text.push_str(" ...");
                }
            }
            if entry.hr < 0 {
                let _ = write!(text, " hr=0x{:08X}", entry.hr as u32);
            }
            text.push('\n');
        }
        text
    }
}

fn seconds(ms: i64) -> String {
    let sign = if ms < 0 { "-" } else { "" };
    let ms = ms.unsigned_abs();
    format!("{sign}{}.{:03}", ms / 1000, ms % 1000)
}

fn size(size: Option<(u32, u32)>) -> String {
    size.map_or_else(|| "?".to_owned(), |(w, h)| format!("{w}x{h}"))
}

static LOG: Mutex<EventLog> = Mutex::new(EventLog::new());

pub fn with<R>(f: impl FnOnce(&mut EventLog) -> R) -> R {
    f(&mut LOG.lock().unwrap_or_else(PoisonError::into_inner))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::subs::bitmap::Rect;

    fn event(start_ms: i64, end_ms: Option<i64>, rects: usize) -> Event {
        Event {
            start_ms,
            end_ms,
            canvas: Some((720, 480)),
            video: None,
            rects: (0..rects)
                .map(|at| Rect::new(at as i32 * 10, 400, 1, 1, vec![0], &[0xFFFF_FFFF]))
                .collect(),
        }
    }

    #[test]
    fn reports_totals_and_events_oldest_first() {
        let mut log = EventLog::new();
        log.bind(7);
        log.record(&event(1000, Some(2500), 1), 0);
        log.record(&event(2500, None, 0), 0);
        log.record(&event(-5, Some(9), 2), -2_147_023_728);
        assert_eq!(
            log.report(50),
            "bitmap events: token=7 received=3 clears=1 refused=1 kept=3 (cap 500)\n\
             #1 start=1.000 end=2.500 canvas=720x480 video=? rects=1 [0,400 1x1]\n\
             #2 start=2.500 end=open canvas=720x480 video=? clear\n\
             #3 start=-0.005 end=0.009 canvas=720x480 video=? rects=2 [0,400 1x1] [10,400 1x1] hr=0x80070490\n"
        );
        assert!(log.report(1).ends_with("#3 start=-0.005 end=0.009 canvas=720x480 video=? rects=2 [0,400 1x1] [10,400 1x1] hr=0x80070490\n"));
        log.bind(8);
        assert_eq!(
            log.report(50),
            "bitmap events: token=8 received=0 clears=0 refused=0 kept=0 (cap 500)\n"
        );
    }

    #[test]
    fn ring_keeps_the_last_capacity_events() {
        let mut log = EventLog::new();
        for at in 0..(CAPACITY as i64 + 20) {
            log.record(&event(at, None, 9), 0);
        }
        let report = log.report(CAPACITY + 100);
        assert_eq!(report.lines().count(), CAPACITY + 1);
        assert!(
            report
                .lines()
                .nth(1)
                .unwrap()
                .starts_with("#21 start=0.020 ")
        );
        assert!(report.lines().nth(1).unwrap().ends_with(" ..."));
    }
}
