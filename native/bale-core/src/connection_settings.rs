//! Port of `src/Bale.Core/Settings/ConnectionSettings.cs` (slice 13 of `docs/rust-port.md`).
//!
//! Settings → Playback's Streaming and Connection groups (TvSettingsScreen.kt "Streaming",
//! TvConnectionSettings.kt; the buffering-quality design's "Reporting and display").

use serde::{Deserialize, Serialize};

const TICKS_PER_SECOND: f64 = 10_000_000.0;
const TICKS_PER_MINUTE: f64 = 600_000_000.0;

pub const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionSpeedNoticeKind {
    TryAgain,
    StopPlayback,
    Failed,
    NotSaved,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectionSpeedNoticeDto {
    pub kind: ConnectionSpeedNoticeKind,
    pub retry_until_ticks: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ProbeInput {
    pub kbps: i32,
    pub lower_bound: bool,
    pub measured_at_ticks: Option<i64>,
    pub transport: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PlaybackSampleInput {
    pub kbps: i32,
    pub measured_at_ticks: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct LearnedLimitInput {
    pub kbps: i32,
    pub observed_month: Option<u32>,
    pub observed_day: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ConnectionStateInput {
    pub probe: Option<ProbeInput>,
    pub playback_sample: Option<PlaybackSampleInput>,
    pub learned_limit: Option<LearnedLimitInput>,
    pub auto_budget_kbps: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ConnectionSettingsViewDto {
    pub mode_shown: bool,
    pub mode_value: String,
    pub learned_limit: Option<String>,
    pub connection_shown: bool,
    pub skipped: bool,
    pub test_value: String,
    pub speed_line: Option<String>,
    pub notice: Option<String>,
    pub budget: Option<String>,
}

/// Settings' rate text: Mbps rounded down, one decimal below 10 Mbps, whole from 10, kbps below 1 Mbps,
/// no digit grouping. Rounding down keeps lower bounds and budgets from overstating the link.
fn format_rate(kbps: i32) -> String {
    if kbps < 1000 {
        return format!("{kbps} kbps");
    }
    if kbps < 10_000 {
        let tenths = kbps / 100;
        return format!("{}.{} Mbps", tenths / 10, tenths % 10);
    }
    format!("{} Mbps", kbps / 1000)
}

fn mode_label(mode: &str) -> &'static str {
    match mode {
        "never" => "Never",
        "ask" => "Ask first",
        _ => "Automatically",
    }
}

/// The network a probe ran on: "Wi-Fi", "Ethernet", "cellular", else "this connection".
fn transport(value: Option<&str>) -> &'static str {
    match value {
        Some("wifi") => "Wi-Fi",
        Some("ethernet") => "Ethernet",
        Some("cellular") => "cellular",
        _ => "this connection",
    }
}

fn count(n: i32, one: &str, other: &str) -> String {
    let template = if n == 1 { one } else { other };
    template.replace("{0}", &n.to_string())
}

/// "just now" under a minute, then whole minutes, hours and days, rounded down; None for an unknown time.
fn age(measured_at_ticks: Option<i64>, now_ticks: i64) -> Option<String> {
    let measured = measured_at_ticks?;
    let total_minutes = (now_ticks - measured) as f64 / TICKS_PER_MINUTE;
    let minutes = if total_minutes <= 0.0 {
        0_i64
    } else {
        total_minutes as i64
    };
    Some(match minutes {
        m if m < 1 => "just now".to_owned(),
        m if m < 60 => count(m as i32, "{0} minute ago", "{0} minutes ago"),
        m if m < 24 * 60 => count((m / 60) as i32, "{0} hour ago", "{0} hours ago"),
        m => count(
            (m / (24 * 60)).min(i32::MAX as i64) as i32,
            "{0} day ago",
            "{0} days ago",
        ),
    })
}

/// "Limited to 44 Mbps after buffering on Oct 17", the day in this device's time zone.
fn learned_limit_label(limit: &LearnedLimitInput) -> String {
    let rate = format_rate(limit.kbps);
    match (limit.observed_month, limit.observed_day) {
        (Some(month), Some(day)) if (1..=12).contains(&month) => {
            format!(
                "Limited to {rate} after buffering on {} {day}",
                MONTHS[(month - 1) as usize]
            )
        }
        _ => format!("Limited to {rate} after buffering"),
    }
}

/// The latest speed test, else the server's playback sample as a lower bound, else "Not measured yet".
/// A server time ahead of this clock counts as just now.
fn speed_line(
    probe: Option<&ProbeInput>,
    playback_sample: Option<&PlaybackSampleInput>,
    now_ticks: i64,
) -> String {
    if let Some(probe) = probe {
        let rate = format_rate(probe.kbps);
        let ago = age(probe.measured_at_ticks, now_ticks);
        let network = transport(probe.transport.as_deref());
        let shown = if probe.lower_bound {
            format!("Faster than {rate}")
        } else {
            rate
        };
        return match ago {
            None => format!("{shown} · measured on {network}"),
            Some(ago) => format!("{shown} · measured {ago} on {network}"),
        };
    }
    if let Some(sample) = playback_sample {
        let rate = format_rate(sample.kbps);
        let ago = age(sample.measured_at_ticks, now_ticks);
        return match ago {
            None => format!("Faster than {rate} · seen during playback"),
            Some(ago) => format!("Faster than {rate} · seen during playback {ago}"),
        };
    }
    "Not measured yet".to_owned()
}

/// The notice for one Test speed: media active, nothing measured, a 429, or a result the server did not keep.
pub fn notice_for_test(
    media_active: bool,
    has_outcome: bool,
    retry_after_ticks: Option<i64>,
    has_result: bool,
    report_accepted: bool,
    now_ticks: i64,
) -> Option<ConnectionSpeedNoticeDto> {
    if media_active {
        return Some(ConnectionSpeedNoticeDto {
            kind: ConnectionSpeedNoticeKind::StopPlayback,
            retry_until_ticks: None,
        });
    }
    if !has_outcome {
        return Some(ConnectionSpeedNoticeDto {
            kind: ConnectionSpeedNoticeKind::Failed,
            retry_until_ticks: None,
        });
    }
    if let Some(wait) = retry_after_ticks {
        return Some(ConnectionSpeedNoticeDto {
            kind: ConnectionSpeedNoticeKind::TryAgain,
            retry_until_ticks: Some(now_ticks.wrapping_add(wait)),
        });
    }
    if !has_result {
        return Some(ConnectionSpeedNoticeDto {
            kind: ConnectionSpeedNoticeKind::Failed,
            retry_until_ticks: None,
        });
    }
    if report_accepted {
        None
    } else {
        Some(ConnectionSpeedNoticeDto {
            kind: ConnectionSpeedNoticeKind::NotSaved,
            retry_until_ticks: None,
        })
    }
}

/// The line under the row; None once a 429's wait has passed (the notice then hides).
fn notice_text(
    kind: ConnectionSpeedNoticeKind,
    retry_until_ticks: Option<i64>,
    now_ticks: i64,
) -> Option<String> {
    match kind {
        ConnectionSpeedNoticeKind::TryAgain => match retry_until_ticks {
            Some(until) if until > now_ticks => {
                let seconds = ((until - now_ticks) as f64 / TICKS_PER_SECOND).ceil() as i32;
                Some(count(
                    seconds,
                    "Try again in {0} second",
                    "Try again in {0} seconds",
                ))
            }
            _ => None,
        },
        ConnectionSpeedNoticeKind::StopPlayback => {
            Some("Stop playback before testing, then try again.".to_owned())
        }
        ConnectionSpeedNoticeKind::NotSaved => {
            Some("Couldn’t save the speed test. Try again.".to_owned())
        }
        ConnectionSpeedNoticeKind::Failed => {
            Some("Couldn’t measure the connection speed. Try again.".to_owned())
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn build(
    mode_supported: bool,
    mode_value: &str,
    connection: Option<&ConnectionStateInput>,
    offered: bool,
    metered: bool,
    testing: bool,
    notice: Option<&ConnectionSpeedNoticeDto>,
    now_ticks: i64,
) -> ConnectionSettingsViewDto {
    let limit = connection.and_then(|c| c.learned_limit.as_ref());
    // Never ignores the limit, so neither the row nor a budget that counts it shows (ConnectionSpeedUiState.shownIn).
    let never = mode_value == "never";
    let budget_kbps = if metered || (never && limit.is_some()) {
        None
    } else {
        connection.and_then(|c| c.auto_budget_kbps)
    };
    ConnectionSettingsViewDto {
        mode_shown: mode_supported,
        mode_value: mode_label(mode_value).to_owned(),
        learned_limit: if never {
            None
        } else {
            limit.map(learned_limit_label)
        },
        connection_shown: offered,
        skipped: metered,
        test_value: if testing { "Testing…" } else { "Test speed" }.to_owned(),
        speed_line: if metered {
            None
        } else {
            Some(speed_line(
                connection.and_then(|c| c.probe.as_ref()),
                connection.and_then(|c| c.playback_sample.as_ref()),
                now_ticks,
            ))
        },
        notice: if metered {
            None
        } else {
            notice.and_then(|n| notice_text(n.kind, n.retry_until_ticks, now_ticks))
        },
        budget: budget_kbps.map(|kbps| {
            format!(
                "Auto plays videos up to {} without converting them.",
                format_rate(kbps)
            )
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_rates_rounding_down() {
        assert_eq!(format_rate(850), "850 kbps");
        assert_eq!(format_rate(9_990), "9.9 Mbps");
        assert_eq!(format_rate(10_000), "10 Mbps");
        assert_eq!(format_rate(48_000), "48 Mbps");
        assert_eq!(format_rate(115_900), "115 Mbps");
    }

    #[test]
    fn ages_round_down_and_future_is_just_now() {
        let now = 639_000_000_000_000_000_i64;
        assert_eq!(age(None, now), None);
        assert_eq!(age(Some(now), now).as_deref(), Some("just now"));
        assert_eq!(
            age(Some(now + 300 * 10_000_000), now).as_deref(),
            Some("just now")
        );
        assert_eq!(
            age(Some(now - 60 * 10_000_000), now).as_deref(),
            Some("1 minute ago")
        );
        assert_eq!(
            age(Some(now - (59 * 60 + 59) * 10_000_000), now).as_deref(),
            Some("59 minutes ago")
        );
        assert_eq!(
            age(Some(now - 3600 * 10_000_000), now).as_deref(),
            Some("1 hour ago")
        );
        assert_eq!(
            age(Some(now - 24 * 3600 * 10_000_000), now).as_deref(),
            Some("1 day ago")
        );
    }

    #[test]
    fn retry_notice_counts_down_and_hides() {
        let now = 1_000_000_000_i64;
        let notice = notice_for_test(false, true, Some(30 * 10_000_000), false, false, now)
            .expect("retry notice");
        assert_eq!(
            notice_text(notice.kind, notice.retry_until_ticks, now).as_deref(),
            Some("Try again in 30 seconds")
        );
        assert_eq!(
            notice_text(notice.kind, notice.retry_until_ticks, now + 295_000_000).as_deref(),
            Some("Try again in 1 second")
        );
        assert_eq!(
            notice_text(notice.kind, notice.retry_until_ticks, now + 300_000_000),
            None
        );
    }

    /// What the first version of Settings (ConnectionSettings.cs) got, and what it showed of it.
    #[derive(Deserialize)]
    struct Recorded {
        mode_supported: bool,
        mode_value: String,
        connection: Option<ConnectionStateInput>,
        offered: bool,
        metered: bool,
        testing: bool,
        notice: Option<ConnectionSpeedNoticeDto>,
        now_ticks: i64,
        shown: Shown,
    }

    #[derive(Debug, Deserialize, PartialEq)]
    struct Shown {
        mode_shown: bool,
        mode_value: String,
        learned_limit: Option<String>,
        connection_shown: bool,
        skipped: bool,
        test_value: String,
        speed_line: Option<String>,
        notice: Option<String>,
        budget: Option<String>,
    }

    #[test]
    fn the_connection_shows_as_in_the_first_version() {
        let cases = include_str!("../tests/fixtures/connection-settings-views.json");
        let cases: Vec<Recorded> = serde_json::from_str(cases).unwrap();
        assert_eq!(cases.len(), 120);
        for (number, case) in cases.into_iter().enumerate() {
            let view = build(
                case.mode_supported,
                &case.mode_value,
                case.connection.as_ref(),
                case.offered,
                case.metered,
                case.testing,
                case.notice.as_ref(),
                case.now_ticks,
            );
            let shown = Shown {
                mode_shown: view.mode_shown,
                mode_value: view.mode_value,
                learned_limit: view.learned_limit,
                connection_shown: view.connection_shown,
                skipped: view.skipped,
                test_value: view.test_value,
                speed_line: view.speed_line,
                notice: view.notice,
                budget: view.budget,
            };
            assert_eq!(shown, case.shown, "{number}");
        }
    }

    #[test]
    fn a_speed_from_playback_is_a_lower_bound_and_a_test_counts_before_it() {
        let now = 639_000_000_000_000_000_i64;
        let hour = 3600 * 10_000_000;
        let sample = PlaybackSampleInput {
            kbps: 51_200,
            measured_at_ticks: Some(now - 2 * hour),
        };
        let probe = |kbps, lower_bound, ago, transport: &str| ProbeInput {
            kbps,
            lower_bound,
            measured_at_ticks: Some(now - ago),
            transport: Some(transport.to_owned()),
        };
        let wired = probe(115_900, true, hour * 119 / 60, "ethernet");
        let other = probe(9_990, false, 20 * 10_000_000, "other");
        for (probe, sample, line) in [
            (None, None, "Not measured yet"),
            (
                Some(&wired),
                None,
                "Faster than 115 Mbps · measured 1 hour ago on Ethernet",
            ),
            (
                None,
                Some(&sample),
                "Faster than 51 Mbps · seen during playback 2 hours ago",
            ),
            (
                Some(&other),
                Some(&sample),
                "9.9 Mbps · measured just now on this connection",
            ),
        ] {
            assert_eq!(speed_line(probe, sample, now), line);
        }
        let limit = LearnedLimitInput {
            kbps: 850,
            observed_month: None,
            observed_day: None,
        };
        let label = learned_limit_label(&limit);
        assert_eq!(label, "Limited to 850 kbps after buffering");
    }
}
