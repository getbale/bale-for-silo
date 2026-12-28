//! How much of the processor the program needed since the statistics were last read: their row "CPU".

use bale_core::dotnet::format_fixed;

const TICKS_PER_SECOND: f64 = 10_000_000.0;

#[derive(Debug, Default)]
pub struct ProcessCpu {
    /// The time the program had had, and when that was.
    last: Option<(Option<u64>, f64)>,
    failure: Option<i32>,
}

impl ProcessCpu {
    /// `ticks`: the time that the program has had, or why Windows doesn't say. A new reason goes into the log.
    pub fn read(
        &mut self,
        ticks: Result<u64, i32>,
        seconds: f64,
        processors: usize,
        log: &mut dyn FnMut(&str),
    ) -> String {
        let failure = ticks.err();
        let words = |code: i32| format!("GetProcessTimes unavailable: 0x{code:08X}");
        if let Some(code) = failure.filter(|_| failure != self.failure) {
            log(&format!("player: {}", words(code)));
        }
        self.failure = failure;
        let ticks = ticks.ok();
        let before = self.last.replace((ticks, seconds));
        match failure {
            Some(code) => format!("{} · {processors} CPUs", words(code)),
            None => usage(before, ticks, seconds, processors),
        }
    }
}

fn usage(
    before: Option<(Option<u64>, f64)>,
    ticks: Option<u64>,
    seconds: f64,
    processors: usize,
) -> String {
    let since = before.and_then(|(before, at)| Some((ticks?.checked_sub(before?)?, seconds - at)));
    let Some((ticks, wall)) = since.filter(|(_, wall)| *wall > 0.0) else {
        return format!("unavailable · {processors} CPUs");
    };
    // The film plays, so a count that stands still isn't one.
    if ticks == 0 {
        return format!("unavailable (process times did not advance) · {processors} CPUs");
    }
    let cores = ticks as f64 / TICKS_PER_SECOND / wall;
    let percent = cores / processors.max(1) as f64 * 100.0;
    format!(
        "{} cores · {}% of {processors} CPUs",
        format_fixed(cores, 3),
        format_fixed(percent, 1)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: u64 = 10_000_000;

    fn quiet(_: &str) {}

    #[test]
    fn the_row_counts_from_the_last_look() {
        let mut cpu = ProcessCpu::default();
        let first = cpu.read(Ok(SECOND), 100.0, 8, &mut quiet);
        assert_eq!(first, "unavailable · 8 CPUs");
        let second = cpu.read(Ok(SECOND * 13), 110.0, 8, &mut quiet);
        assert_eq!(second, "1.200 cores · 15.0% of 8 CPUs");
        // Two looks at the same time, and a count that stands still.
        let same = cpu.read(Ok(SECOND * 14), 110.0, 8, &mut quiet);
        assert_eq!(same, "unavailable · 8 CPUs");
        let still = cpu.read(Ok(SECOND * 14), 111.0, 8, &mut quiet);
        assert_eq!(
            still,
            "unavailable (process times did not advance) · 8 CPUs"
        );
        let back = cpu.read(Ok(SECOND), 112.0, 8, &mut quiet);
        assert_eq!(back, "unavailable · 8 CPUs");
    }

    #[test]
    fn a_small_share_keeps_its_decimals() {
        for (used, seconds, processors, expected) in [
            (SECOND * 5 / 2, 1.0, 6, "2.500 cores · 41.7% of 6 CPUs"),
            (SECOND / 125, 1.0, 8, "0.008 cores · 0.1% of 8 CPUs"),
            (SECOND / 125, 2.0, 8, "0.004 cores · 0.1% of 8 CPUs"),
        ] {
            let mut cpu = ProcessCpu::default();
            cpu.read(Ok(0), 1.0, processors, &mut quiet);
            let row = cpu.read(Ok(used), 1.0 + seconds, processors, &mut quiet);
            assert_eq!(row, expected);
        }
    }

    #[test]
    fn a_reason_is_logged_once() {
        let (mut cpu, mut lines) = (ProcessCpu::default(), Vec::new());
        let denied = Err(0x8007_0005_u32.cast_signed());
        for at in [1.0, 2.0] {
            let row = cpu.read(denied, at, 6, &mut |line| lines.push(line.to_owned()));
            assert_eq!(row, "GetProcessTimes unavailable: 0x80070005 · 6 CPUs");
        }
        assert_eq!(
            lines,
            ["player: GetProcessTimes unavailable: 0x80070005".to_owned()]
        );
        // What comes after it has nothing to count from.
        let next = cpu.read(Ok(SECOND), 3.0, 6, &mut quiet);
        assert_eq!(next, "unavailable · 6 CPUs");
    }
}
