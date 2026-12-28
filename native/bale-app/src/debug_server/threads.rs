//! `threads`: which of the program's threads used the processors for some seconds, by their names or else by the library they began
//! in. A thread that begins or ends meanwhile counts only as far as both looks see it, so the whole program's time is there too.

use std::collections::HashMap;
use std::fmt::Write as _;

use bale_core::dotnet::format_fixed;

use super::Around;
use super::answer::{Answer, FAILED};
use super::request::{Query, whole};

const USAGE: &str = "usage: GET /threads?seconds=1..30 (default 10)\n";
/// Windows counts a thread's time in these.
const TICKS_A_SECOND: f64 = 1e7;

/// One thread at one moment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Thread {
    pub id: u32,
    pub group: String,
    /// The time that it has had.
    pub ticks: u64,
}

/// `seconds=1..30`, or ten. None: something else is asked for.
pub fn seconds(query: &Query) -> Option<u64> {
    match query.get("seconds") {
        _ if query.len() > 1 => None,
        Some(seconds) => whole(seconds).filter(|seconds| (1..=30).contains(seconds)),
        None => query.is_empty().then_some(10),
    }
}

pub fn answer(query: &Query, around: &impl Around) -> Answer {
    let Some(seconds) = seconds(query) else {
        return Answer::bad(USAGE);
    };
    measure(seconds, around).unwrap_or_else(|why| Answer::text(FAILED, format!("{why}\n")))
}

fn measure(seconds: u64, around: &impl Around) -> Result<Answer, String> {
    let media = around.media();
    let whole_before = media.process_ticks();
    let before = media.threads()?;
    let begun = around.now_ms();
    around.sleep(seconds * 1000);
    let after = media.threads()?;
    let whole = media.process_ticks().zip(whole_before);
    let whole = whole.map(|(after, before)| after.saturating_sub(before));
    let took = (around.now_ms() - begun) as f64 / 1000.0;
    Ok(Answer::ok(describe(&before, &after, whole, took)))
}

fn describe(before: &[Thread], after: &[Thread], whole: Option<u64>, seconds: f64) -> String {
    let had: HashMap<_, _> = before.iter().map(|t| (t.id, t.ticks)).collect();
    let mut groups: Vec<(&str, u32, u64)> = Vec::new();
    for thread in after {
        // An id with less time than before is another thread's by now.
        let ticks = had.get(&thread.id);
        let ticks = ticks.and_then(|had| thread.ticks.checked_sub(*had));
        let ticks = ticks.unwrap_or(0);
        match groups.iter_mut().find(|(name, ..)| *name == thread.group) {
            Some(group) => {
                group.1 += 1;
                group.2 += ticks;
            }
            None => groups.push((&thread.group, 1, ticks)),
        }
    }
    let cores = |ticks: u64| format_fixed(ticks as f64 / TICKS_A_SECOND / seconds, 3);
    let sum = groups.iter().map(|(.., ticks)| ticks).sum();
    let mut text = format!(
        "window={}s threads={} sum={} cores",
        format_fixed(seconds, 2),
        after.len(),
        cores(sum)
    );
    if let Some(whole) = whole {
        _ = write!(text, " process={} cores", cores(whole));
    }
    text.push('\n');
    groups.sort_by_key(|(.., ticks)| std::cmp::Reverse(*ticks));
    for (name, threads, ticks) in groups {
        _ = writeln!(text, "{} cores  {threads} threads  {name}", cores(ticks));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn thread(id: u32, group: &str, ticks: u64) -> Thread {
        let group = group.to_owned();
        Thread { id, group, ticks }
    }

    #[test]
    fn threads_of_one_name_are_one_line_and_the_busiest_comes_first() {
        let before = [
            thread(1, "start:Bale.exe", 5_000_000),
            thread(2, "name:dav1d-worker", 10_000_000),
            thread(3, "name:dav1d-worker", 0),
            thread(4, "start:gone.dll", 1),
        ];
        let after = [
            thread(1, "start:Bale.exe", 6_000_000),
            thread(2, "name:dav1d-worker", 30_000_000),
            // The id is another thread's by now, and the next one is new.
            thread(3, "name:dav1d-worker", 10_000_000),
            thread(5, "start:unknown", 90_000_000),
        ];
        assert_eq!(
            describe(&before, &after, Some(35_000_000), 2.0),
            "window=2.00s threads=4 sum=1.550 cores process=1.750 cores\n\
             1.500 cores  2 threads  name:dav1d-worker\n\
             0.050 cores  1 threads  start:Bale.exe\n\
             0.000 cores  1 threads  start:unknown\n"
        );
        let less = [thread(1, "start:Bale.exe", 4_000_000)];
        assert_eq!(
            describe(&before, &less, None, 10.02),
            "window=10.02s threads=1 sum=0.000 cores\n0.000 cores  1 threads  start:Bale.exe\n"
        );
    }

    #[test]
    fn it_takes_one_to_thirty_seconds() {
        assert_eq!(seconds(&Query::default()), Some(10));
        for (text, expected) in [("1", Some(1)), ("30", Some(30)), ("0", None), ("31", None)] {
            assert_eq!(seconds(&Query::of(&[("seconds", text)])), expected);
        }
        for text in ["", " 5", "+5", "5.0", "x"] {
            assert_eq!(seconds(&Query::of(&[("seconds", text)])), None, "{text}");
        }
        assert_eq!(seconds(&Query::of(&[("other", "5")])), None);
        assert_eq!(
            seconds(&Query::of(&[("seconds", "5"), ("other", "5")])),
            None
        );
    }
}
