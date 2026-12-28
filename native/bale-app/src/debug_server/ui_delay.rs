//! `ui-delay`: how long the window's thread keeps a caller waiting. Key presses wait in the same line, so it shows what a page loses
//! to whatever runs beside it.

use std::fmt::Write as _;

use bale_core::dotnet::format_fixed;

use super::Around;
use super::answer::Answer;
use super::request::Query;
use super::threads::seconds;

const USAGE: &str = "usage: GET /ui-delay?seconds=1..30 (default 10)\n";

/// One empty piece of work: when it was handed over since the beginning, and how long it waited, in ms.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Delay {
    pub at: f64,
    pub waited: f64,
}

pub fn answer(query: &Query, around: &impl Around) -> Answer {
    let Some(seconds) = seconds(query) else {
        return Answer::bad(USAGE);
    };
    Answer::ok(describe(&around.media().ui_delays(seconds)))
}

fn describe(delays: &[Delay]) -> String {
    let mut sorted: Vec<_> = delays.iter().map(|delay| delay.waited).collect();
    sorted.sort_by(f64::total_cmp);
    let count = sorted.len();
    let at = |share: f64| {
        let place = (share * count as f64) as usize;
        let waited = sorted.get(place.min(count.saturating_sub(1)));
        format_fixed(waited.copied().unwrap_or(0.0), 1)
    };
    let over = |ms: f64| sorted.iter().filter(|waited| **waited > ms).count();
    let mut text = format!(
        "ui delay: n={count} median={} p95={} p99={} max={} ms; over 16 ms: {}, over 33: {}, over 100: {}\n",
        at(0.5),
        at(0.95),
        at(0.99),
        at(1.0),
        over(16.0),
        over(33.0),
        over(100.0)
    );
    for second in delays.chunk_by(|one, next| second_of(one) == second_of(next)) {
        let waited = second.iter().map(|delay| delay.waited);
        let longest = waited.clone().fold(0.0, f64::max);
        let total: f64 = waited.map(|ms| (ms - 16.0).max(0.0)).sum();
        _ = writeln!(
            text,
            "  {:2} s  n={} max={} total over 16 ms={}",
            second_of(&second[0]),
            second.len(),
            format_fixed(longest, 1),
            format_fixed(total, 0)
        );
    }
    text
}

fn second_of(delay: &Delay) -> u64 {
    (delay.at / 1000.0) as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delays_are_told_as_a_whole_and_second_by_second() {
        let delay = |at, waited| Delay { at, waited };
        let delays = [
            delay(0.0, 0.25),
            delay(10.0, 17.0),
            delay(990.0, 40.5),
            delay(1000.0, 0.05),
            delay(12_000.0, 10_000.0),
        ];
        assert_eq!(
            describe(&delays),
            "ui delay: n=5 median=17.0 p95=10000.0 p99=10000.0 max=10000.0 ms; over 16 ms: 3, over 33: 2, over 100: 1\n  \
             \u{20}0 s  n=3 max=40.5 total over 16 ms=26\n  \
             \u{20}1 s  n=1 max=0.1 total over 16 ms=0\n  \
             12 s  n=1 max=10000.0 total over 16 ms=9984\n"
        );
    }
}
