//! What is known of the connection, for the debug server.

use std::fmt::{Display, Write as _};

use super::Known;
use super::reading::{Moment, TICKS_PER_SECOND};
use crate::app_session::moment;

impl Known {
    /// Line by line. Never an address.
    pub fn lines(&self, now: i64) -> String {
        let mut lines = String::new();
        let mut line = |text: String| _ = writeln!(lines, "{text}");
        line(match &self.schedule {
            None => "Schedule: none (no connection_speed_v1 or not read yet)".to_owned(),
            Some(schedule) => format!(
                "Schedule: target={} kbps automatic={} max_age={:.1} d",
                or(schedule.target_kbps, "none"),
                schedule.is_automatic,
                schedule.max_age.as_secs_f64() / 86_400.0
            ),
        });
        let state = self.state.as_ref();
        let (connection, budget) = state
            .map(|state| (state.connection.as_deref(), state.auto_budget_kbps))
            .unwrap_or_default();
        line(format!(
            "Connection: {} budget={} kbps",
            or(connection, "unknown"),
            or(budget, "none")
        ));
        if let Some(probe) = state.and_then(|state| state.probe.as_ref()) {
            line(format!(
                "Probe: {} kbps lower_bound={} transport={} age={}",
                probe.kbps,
                probe.lower_bound,
                or(probe.transport.as_deref(), "?"),
                age(&probe.measured_at, now)
            ));
        }
        if let Some(sample) = state.and_then(|state| state.playback_sample.as_ref()) {
            let age = age(&sample.measured_at, now);
            line(format!("Playback sample: {} kbps age={age}", sample.kbps));
        }
        if let Some(limit) = state.and_then(|state| state.learned_limit.as_ref()) {
            line(format!("Learned limit: {} kbps", limit.kbps));
        }
        let held_until = self
            .held_until
            .and_then(|ticks| moment::text(ticks / 10_000));
        line(format!(
            "Metered: {} held_until={}",
            self.is_metered,
            or(held_until, "none")
        ));
        line(format!(
            "Start estimate: {} kbps",
            or(self.estimate(now), "none")
        ));
        let test = Some(self.last_test.as_str()).filter(|test| !test.is_empty());
        line(format!("Last test: {}", or(test, "none")));
        lines
    }

    /// What a start would say of the connection. It reads the server's conditions anew.
    fn estimate(&self, now: i64) -> Option<i32> {
        if self.is_metered {
            return None;
        }
        self.schedule.as_ref()?.estimate(self.state.as_ref()?, now)
    }
}

fn or(value: Option<impl Display>, none: &str) -> String {
    value.map_or_else(|| none.to_owned(), |value| value.to_string())
}

fn age(measured_at: &Moment, now: i64) -> String {
    measured_at.ticks().map_or_else(
        || "?".to_owned(),
        |ticks| format!("{} min", (now - ticks) / (60 * TICKS_PER_SECOND)),
    )
}
