//! How long the tone map's stage takes on the graphics processor: `gpu-timing`, and the statistics' row "Stage GPU". bale_gpu
//! measures it with event queries: the total is an upper bound, and a pass alone can't be timed.

use bale_core::dotnet::format_fixed;

/// bale_gpu's `BaleToneMapTimingStats`. The first of the averages and maxima is the total, the second the resolution of its end.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stats {
    pub session: u64,
    pub window: u64,
    /// 0 nothing measured, 1 collecting, 2 disabled, 3 the stage is gone.
    pub state: u32,
    pub frames: u32,
    pub valid: u32,
    pub disjoint: u32,
    pub unavailable: u32,
    pub pending: u32,
    pub error: i32,
    /// Why it is disabled.
    pub reserved: u32,
    pub avg_ms: [f64; 4],
    pub max_ms: [f64; 4],
}

/// Of one film: a stage from before it opened isn't its own.
#[derive(Debug)]
pub struct StageTiming {
    /// The last stage before the film. None: bale_gpu was busy.
    baseline: Option<u64>,
    is_on: bool,
    /// The session and the window that the log has.
    logged: (u64, u64),
    logged_disabled: u64,
    row: String,
}

impl StageTiming {
    /// `is_on`: `gpu-timing on` holds for this film.
    pub fn new(baseline: Option<u64>, is_on: bool) -> Self {
        let row = if !is_on {
            "off (next playback: gpu-timing on)"
        } else if baseline.is_none() {
            "unavailable (native snapshot busy at mount)"
        } else {
            "waiting for a measured stage"
        };
        Self {
            baseline,
            is_on,
            logged: (0, 0),
            logged_disabled: 0,
            row: row.to_owned(),
        }
    }

    /// The row. None for `stats`: bale_gpu is busy, so the last one stays.
    pub fn read(&mut self, stats: Option<&Stats>, log: &mut dyn FnMut(&str)) -> String {
        let is_ours = |stats: &&Stats| self.baseline.is_some_and(|last| stats.session > last);
        if let Some(stats) = stats.filter(|_| self.is_on).filter(is_ours) {
            self.log_new(stats, log);
            let state = match stats.state {
                2 => disabled(stats),
                3 => "closed".to_owned(),
                _ => "collecting".to_owned(),
            };
            self.row = if stats.window == 0 {
                format!("{state} (window: 240 frames)")
            } else {
                format!("{} · {state}", describe_window(stats))
            };
        }
        self.row.clone()
    }

    /// Each window and each failure once.
    fn log_new(&mut self, stats: &Stats, log: &mut dyn FnMut(&str)) {
        let window = (stats.session, stats.window);
        if stats.state == 2 {
            if self.logged_disabled != stats.session {
                log(&format!("Bale stage gpu: {}", disabled(stats)));
                self.logged_disabled = stats.session;
            }
        } else if stats.window > 0 && window != self.logged {
            log(&format!("Bale stage gpu: {}", describe_window(stats)));
            self.logged = window;
        }
    }
}

fn disabled(stats: &Stats) -> String {
    let reason = match stats.reserved {
        1 => "query creation failed",
        2 => "query data size mismatch",
        3 => "GetData failed",
        4 => "zero QPC frequency",
        5 => "invalid event sequence",
        6 => "timing panic contained",
        7 => "context is not immediate",
        8 => "device failure",
        9 => "no event poll thread",
        10 => "event never completed",
        _ => "query failure",
    };
    format!("disabled ({reason}; query HRESULT 0x{:08X})", stats.error)
}

fn describe_window(stats: &Stats) -> String {
    let ms = |value: f64| format_fixed(value, 3);
    let timing = if stats.valid == 0 {
        "total unavailable (no completed event pairs)".to_owned()
    } else {
        format!(
            "total avg/max {}/{} ms (upper bound) · end resolution {}/{} ms",
            ms(stats.avg_ms[0]),
            ms(stats.max_ms[0]),
            ms(stats.avg_ms[1]),
            ms(stats.max_ms[1])
        )
    };
    format!(
        "frames={} {timing} · valid={} unavailable={} pending={} · session={} window={}",
        stats.frames, stats.valid, stats.unavailable, stats.pending, stats.session, stats.window
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window() -> Stats {
        Stats {
            session: 2,
            window: 1,
            state: 1,
            frames: 240,
            valid: 60,
            unavailable: 180,
            pending: 1,
            avg_ms: [10.5, 0.25, 0.0, 0.0],
            max_ms: [12.0, 0.5, 0.0, 0.0],
            ..Stats::default()
        }
    }

    /// The row, and the line that the log got with it.
    fn read(timing: &mut StageTiming, stats: &Stats) -> (String, Option<String>) {
        let mut lines = Vec::new();
        let row = timing.read(Some(stats), &mut |line| lines.push(line.to_owned()));
        assert!(lines.len() <= 1);
        (row, lines.pop())
    }

    #[test]
    fn a_window_is_a_row_and_a_line() {
        let mut timing = StageTiming::new(Some(1), true);
        let words = "frames=240 total avg/max 10.500/12.000 ms (upper bound) · end resolution 0.250/0.500 ms · valid=60 \
                     unavailable=180 pending=1 · session=2 window=1";
        let (row, line) = read(&mut timing, &window());
        assert_eq!(row, format!("{words} · collecting"));
        assert_eq!(line, Some(format!("Bale stage gpu: {words}")));
        assert_eq!(size_of::<Stats>(), 112);
    }

    #[test]
    fn a_film_has_only_its_own_stages_and_each_window_once() {
        let mut timing = StageTiming::new(Some(2), true);
        let waits = "waiting for a measured stage".to_owned();
        assert_eq!(read(&mut timing, &window()), (waits.clone(), None));
        assert_eq!(timing.read(None, &mut |_| panic!("nothing is new")), waits);
        let mut stats = window();
        stats.session = 3;
        assert!(read(&mut timing, &stats).1.is_some());
        assert_eq!(read(&mut timing, &stats).1, None);
        stats.window += 1;
        assert!(read(&mut timing, &stats).1.is_some());
        stats.state = 3;
        let (row, line) = read(&mut timing, &stats);
        assert!(row.ends_with(" · closed"), "{row}");
        assert_eq!(line, None);
    }

    #[test]
    fn what_was_not_measured_is_no_zero() {
        let mut timing = StageTiming::new(Some(0), true);
        let mut stats = Stats {
            valid: 0,
            ..window()
        };
        let (row, _) = read(&mut timing, &stats);
        assert!(row.contains("frames=240 total unavailable (no completed event pairs) · valid=0"));
        (stats.window, stats.state) = (0, 0);
        assert_eq!(
            read(&mut timing, &stats).0,
            "collecting (window: 240 frames)"
        );
        let off = read(&mut StageTiming::new(Some(0), false), &window());
        let off_row = "off (next playback: gpu-timing on)".to_owned();
        assert_eq!(off, (off_row, None));
        let busy = read(&mut StageTiming::new(None, true), &window());
        let busy_row = "unavailable (native snapshot busy at mount)".to_owned();
        assert_eq!(busy, (busy_row, None));
    }

    #[test]
    fn a_failure_is_told_once_with_its_reason() {
        for (reason, words) in [
            (0, "query failure"),
            (1, "query creation failed"),
            (2, "query data size mismatch"),
            (3, "GetData failed"),
            (4, "zero QPC frequency"),
            (5, "invalid event sequence"),
            (6, "timing panic contained"),
            (7, "context is not immediate"),
            (8, "device failure"),
            (9, "no event poll thread"),
            (10, "event never completed"),
            (11, "query failure"),
            (u32::MAX, "query failure"),
        ] {
            let mut timing = StageTiming::new(Some(1), true);
            let mut stats = Stats {
                session: 2,
                state: 2,
                error: 0x8000_4005_u32.cast_signed(),
                reserved: reason,
                ..Stats::default()
            };
            let words = format!("disabled ({words}; query HRESULT 0x80004005)");
            let (row, line) = read(&mut timing, &stats);
            assert_eq!(row, format!("{words} (window: 240 frames)"));
            assert_eq!(line, Some(format!("Bale stage gpu: {words}")));
            assert_eq!(read(&mut timing, &stats).1, None);
            // The last window comes with the stage's end.
            stats.window = 1;
            assert_eq!(read(&mut timing, &stats).1, None);
            stats.session += 1;
            assert!(read(&mut timing, &stats).1.is_some());
        }
    }

    #[test]
    fn a_failure_after_a_window_does_not_repeat_the_window() {
        let mut timing = StageTiming::new(Some(1), true);
        let mut stats = window();
        read(&mut timing, &stats);
        (stats.state, stats.reserved) = (2, 3);
        stats.error = 0x887A_0005_u32.cast_signed();
        let words = "disabled (GetData failed; query HRESULT 0x887A0005)";
        let (row, line) = read(&mut timing, &stats);
        assert!(row.ends_with(&format!(" · {words}")), "{row}");
        assert_eq!(line, Some(format!("Bale stage gpu: {words}")));
        assert_eq!(read(&mut timing, &stats).1, None);
    }
}
