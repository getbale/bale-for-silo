//! The words and clocks over the film.

use bale_core::calendar_calls::clock::Region;
use bale_core::catalog::episodes::episode_code;
use bale_core::catalog::title::Title;
use bale_core::dotnet::upper;

use super::facts::Facts;

const HOUR: i64 = 3600;
const DAY_MINUTES: f64 = 24.0 * 60.0;

/// The whole seconds a clock shows.
pub fn whole(seconds: f64) -> i64 {
    if seconds.is_finite() && seconds > 0.0 {
        seconds.min(f64::from(i32::MAX)) as i64
    } else {
        0
    }
}

/// "1:02:03", or "2:03" below an hour unless the film's own length has hours.
pub fn clock(total: i64, has_hours: bool) -> String {
    let (hours, minutes, seconds) = (total / HOUR, total % HOUR / 60, total % 60);
    if hours > 0 || has_hours {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// Where the film is, as its clocks tell it: numbers, so that what didn't change is found without writing it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Clocks {
    pub elapsed: i64,
    /// None: the length isn't known.
    pub left: Option<i64>,
    /// The minute of the day at which the film ends at this rate.
    pub ends: Option<u32>,
    pub fraction: f64,
}

impl Clocks {
    /// `tells_end`: also when the film ends.
    pub fn at(position: f64, facts: &Facts, tells_end: bool) -> Self {
        let length = facts.length();
        let left = length.map(|length| (length - position).max(0.0));
        Self {
            elapsed: whole(position),
            left: left.map(whole),
            ends: left
                .filter(|_| tells_end)
                .and_then(|left| ends_at(left, facts)),
            fraction: fraction(position, length),
        }
    }

    /// "−12:34 · Ends 9:41 PM", or "—".
    pub fn remaining(&self, region: &Region) -> String {
        let Some(left) = self.left else {
            return "—".to_owned();
        };
        let mut text = format!("−{}", clock(left, false));
        if let Some(ends) = self.ends {
            text.push_str(" · Ends ");
            text.push_str(&day_time(ends, region));
        }
        text
    }
}

fn fraction(position: f64, length: Option<f64>) -> f64 {
    match length {
        Some(length) if position.is_finite() => (position / length).clamp(0.0, 1.0),
        _ => 0.0,
    }
}

/// None at the film's end.
fn ends_at(left: f64, facts: &Facts) -> Option<u32> {
    let rate = facts.rate;
    let wall = if rate > 0.0 && rate.is_finite() {
        left / rate
    } else {
        left
    };
    (wall > 0.0).then(|| (((facts.day_seconds + wall) / 60.0).floor() % DAY_MINUTES) as u32)
}

pub fn day_time(minute: u32, region: &Region) -> String {
    region.time(minute / 60, minute % 60)
}

/// "+30s", "−10s".
pub fn change(seconds: i32) -> String {
    if seconds < 0 {
        format!("−{}s", -i64::from(seconds))
    } else {
        format!("+{seconds}s")
    }
}

fn is_episode(title: &Title) -> bool {
    title.kind == "episode"
}

fn said(text: Option<&str>) -> Option<&str> {
    text.map(str::trim).filter(|text| !text.is_empty())
}

/// Over the film's name: "SERIES · S02E04" for an episode, "MOVIE · 2026" for a film; a series' extra shows its series
/// alone and a film's extra its year. Empty when there is nothing.
pub fn eyebrow(title: &Title, episode_number_end: Option<i64>) -> String {
    if is_episode(title)
        && let Some(series) = said(Some(&title.title))
    {
        let code = title
            .season_number
            .zip(title.episode_number)
            .map(|(season, episode)| episode_code(Some(season), episode, episode_number_end));
        return upper(&joined(&[Some(series), code.as_deref()]));
    }
    if let Some(series) = said(title.series_title.as_deref()) {
        return upper(series);
    }
    let year = title.year.filter(|year| *year > 0);
    let year = year.map(|year| year.to_string());
    let kind = (title.kind == "movie").then_some("Movie");
    upper(&joined(&[kind, year.as_deref()]))
}

/// The episode's own title for an episode, the title otherwise.
pub fn headline(title: &Title) -> &str {
    said(title.subtitle.as_deref())
        .filter(|_| is_episode(title))
        .unwrap_or(&title.title)
}

/// The start screen's line of an episode; empty for anything else.
pub fn episode_line(title: &Title, episode_number_end: Option<i64>) -> String {
    if !is_episode(title) {
        return String::new();
    }
    let name = title.subtitle.as_deref();
    let Some(episode) = title.episode_number else {
        return name.unwrap_or_default().to_owned();
    };
    let code = episode_code(title.season_number, episode, episode_number_end);
    let name = name.filter(|name| !name.trim().is_empty());
    joined(&[Some(&code), name])
}

fn joined(parts: &[Option<&str>]) -> String {
    let parts: Vec<&str> = parts.iter().copied().flatten().collect();
    parts.join(" · ")
}
