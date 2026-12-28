//! `bale-cli speed-test`: the test the console runs, from this computer. The server isn't told what it measured.

use std::io::Write;
use std::time::Instant;

use bale_core::connection_speed::read;
use bale_core::meters::{ACCURATE_BYTES, QUICK_BYTES};
use bale_core::playback_calls::connection::{SpeedTestArguments, speed_test};
use serde::Deserialize;

use crate::failure::{Done, Failure};
use crate::session::{Session, TEST_PROFILE};

#[derive(Default, Deserialize)]
struct Report {
    result: Option<Measured>,
    #[serde(default)]
    window_kbps: Vec<i32>,
}

#[derive(Deserialize)]
struct Measured {
    kbps: i32,
    lower_bound: bool,
    bytes: i64,
    duration_ms: i32,
}

pub fn run(session: &Session, quick: bool, out: &mut impl Write) -> Done {
    session.act_as(TEST_PROFILE)?;
    let (schedule, state) = read(&session.api)?;
    let none = || Failure::said("The server offers no connection_speed_v1.");
    let schedule = schedule.ok_or_else(none)?;
    let state = state.unwrap_or_default();
    writeln!(
        out,
        "connection={} target={} budget={}",
        state.connection.as_deref().unwrap_or("unknown"),
        or_none(schedule.target_kbps),
        or_none(state.auto_budget_kbps)
    )?;
    let arguments = SpeedTestArguments {
        address: schedule.address(if quick { QUICK_BYTES } else { ACCURATE_BYTES }),
        quick,
        target_kbps: schedule.target_kbps,
    };
    let began = Instant::now();
    let answer = session.ask(|api| speed_test(api, &arguments))?;
    let took = began.elapsed().as_millis();
    let report = answer.report.map(|json| serde_json::from_str(json.get()));
    let report: Report = report.and_then(Result::ok).unwrap_or_default();
    let kind = if quick { "Quick" } else { "Accurate" };
    match report.result {
        Some(measured) => writeln!(
            out,
            "{kind}: {} kbps lower_bound={} bytes={} duration_ms={} wall_ms={took}",
            measured.kbps, measured.lower_bound, measured.bytes, measured.duration_ms
        )?,
        None => writeln!(
            out,
            "{kind}: measured nothing retry_after_ms={} wall_ms={took}",
            or_none(answer.retry_after_ms)
        )?,
    }
    let windows = report.window_kbps.iter().map(i32::to_string);
    let windows: Vec<String> = windows.collect();
    Ok(writeln!(out, "windows_kbps={}", windows.join(","))?)
}

fn or_none(value: Option<impl ToString>) -> String {
    value.map_or_else(|| "none".to_owned(), |value| value.to_string())
}
