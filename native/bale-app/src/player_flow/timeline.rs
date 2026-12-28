//! The film's own seconds and the player's clock, and where a plan can begin.

use bale_core::dotnet::is_blank;
use bale_core::film_opening::StreamKind;
use bale_core::playback_plan::PlaybackPlan;
use bale_core::playback_seek as seek;
use bale_core::playback_stats::metadata_id;

/// .NET's longest time. A place has always had to lie before it.
const LAST_SECOND: f64 = 922_337_203_685.477_6;

/// What a resumed film goes back, so that the viewer finds their way in, and from which place on.
const REWIND: f64 = 7.0;
const REWINDS_FROM: f64 = 30.0;

const PROGRESSIVE: &str = "server_remux_progressive";

/// The server lost interest in a paused stream by then (silo-web's PROGRESSIVE_REMUX_IDLE_REOPEN_MS).
const IDLE_REOPENS_AFTER_MS: i64 = 60_000;

/// The place a start asks for. None: the server decides.
pub fn start_place(asked: Option<f64>, stored: Option<f64>, keeps_place: bool) -> Option<f64> {
    let asked_for = asked.filter(|place| place.is_finite() && *place >= 0.0);
    let place = asked_for.or(stored.filter(|place| place.is_finite() && *place > 0.0))?;
    let place = place.max(0.0);
    let rewinds = asked != Some(0.0) && !keeps_place && place >= REWINDS_FROM;
    Some(if rewinds { place - REWIND } else { place })
}

/// The film goes on where the viewer left it, less the step back.
pub fn is_rewound(asked: Option<f64>, stored: Option<f64>, place: Option<f64>) -> bool {
    asked.is_none() && matches!((place, stored), (Some(place), Some(stored)) if place < stored)
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Timeline {
    pub source_start: f64,
    pub player_start: f64,
    pub offset: f64,
}

impl Timeline {
    pub fn of(plan: &PlaybackPlan) -> Self {
        let timeline = plan.timeline.as_ref();
        let read = |value: Option<f64>, may_be_negative| seek::finite(value, may_be_negative);
        Self {
            source_start: read(timeline.and_then(|t| t.source_start_seconds), false),
            player_start: read(timeline.and_then(|t| t.player_start_seconds), false),
            offset: read(timeline.and_then(|t| t.timeline_offset_seconds), true),
        }
    }

    pub fn source_for(&self, player: f64) -> Option<f64> {
        seek::map(player, self.offset, false)
    }

    pub fn player_for(&self, source: f64) -> Option<f64> {
        seek::map(source, self.offset, true)
    }

    /// The player's place of a source second that the timeline may not hold.
    pub fn player_or_start(&self, source: f64) -> f64 {
        self.player_for(source).unwrap_or(self.player_start)
    }

    /// The player's clock reads 0 where this player second was.
    pub fn starting_at(self, player: f64) -> Self {
        Self {
            offset: seek::starting_at(self.offset, player).unwrap_or(self.offset),
            ..self
        }
    }

    /// Where a start begins, in player and in source seconds.
    pub fn start_of(&self, place: Option<f64>, asked: Option<f64>) -> (f64, f64) {
        let player = seek::player_start(self.player_start, asked);
        let source = seek::source_start(self.source_start, self.player_start, place, asked);
        (player, source)
    }
}

pub fn is_progressive(plan: &PlaybackPlan) -> bool {
    let delivery = plan.delivery.as_deref().unwrap_or_default();
    delivery.eq_ignore_ascii_case(PROGRESSIVE)
}

/// A progressive remux is one stream from the plan's place on, and begins at its beginning.
pub fn mount_player_start(plan: &PlaybackPlan, player: f64) -> f64 {
    if is_progressive(plan) { 0.0 } else { player }
}

pub fn mount_source_start(plan: &PlaybackPlan, source: f64) -> f64 {
    if is_progressive(plan) {
        Timeline::of(plan).offset
    } else {
        source
    }
}

/// The player's place for a source second, as a mount of this plan takes it.
pub fn mount_at(plan: &PlaybackPlan, source: f64) -> f64 {
    mount_player_start(plan, Timeline::of(plan).player_or_start(source))
}

pub fn reopens_after_idle(plan: &PlaybackPlan, paused_at: Option<i64>, now: i64) -> bool {
    is_progressive(plan) && paused_at.is_some_and(|at| now - at >= IDLE_REOPENS_AFTER_MS)
}

fn seek_plan(plan: &PlaybackPlan) -> seek::Plan {
    let timeline = plan.timeline.as_ref();
    seek::Plan {
        offset: timeline.and_then(|t| t.timeline_offset_seconds),
        source_start: timeline.and_then(|t| t.source_start_seconds),
        duration: plan.source.as_ref().and_then(|s| s.duration_seconds),
        window_start: timeline.and_then(|t| t.seek_window_start_seconds),
        window_end: timeline.and_then(|t| t.seek_window_end_seconds),
        progressive: is_progressive(plan),
        seek_anywhere: timeline.and_then(|t| t.can_seek_anywhere) == Some(true),
    }
}

/// The open stream has this second, as far as the plan says.
pub fn can_seek(plan: &PlaybackPlan, source: f64, stream: StreamKind, can_seek: bool) -> bool {
    seek_plan(plan).can_seek(source, LAST_SECOND, stream == StreamKind::Hls, can_seek)
}

/// A new plan can begin at a seek that was made while it was asked for.
pub fn starts_at(plan: &PlaybackPlan, source: f64) -> bool {
    let protocol = plan.stream.as_ref().and_then(|s| s.protocol.as_deref());
    let is_hls = protocol.is_some_and(|protocol| protocol.eq_ignore_ascii_case("hls"));
    seek_plan(plan).starts_at(source, LAST_SECOND, is_hls)
}

pub fn is_place(source: f64, duration: Option<f64>) -> bool {
    seek::valid_request(source, duration, LAST_SECOND)
}

pub fn player_place(source: f64, timeline: Timeline, duration: Option<f64>) -> Option<f64> {
    seek::player_position(source, timeline.offset, duration, LAST_SECOND)
}

/// A plan's lists are short; the bound keeps the log's line readable anyway.
const LISTED: usize = 8;

/// The plan by its ids for the log, never its address or the server's prose.
pub fn describe(plan: &PlaybackPlan) -> String {
    let warnings = plan.degradation_warnings.iter().flatten();
    let transformations = plan.transformations.iter().flatten();
    let one = |value: &Option<String>| known(value.as_deref());
    let facts = [
        ("delivery", one(&plan.delivery)),
        ("reason", one(&plan.decision_reason)),
        ("requested", one(&plan.requested_media_file_id)),
        ("effective", one(&plan.effective_media_file_id)),
        ("quality", one(&plan.active_quality)),
        ("warnings", list(warnings.map(|w| w.code.as_deref()))),
        (
            "transformations",
            list(transformations.map(|t| t.name.as_deref())),
        ),
    ];
    let mut line = String::from("plan");
    for (key, value) in facts {
        if let Some(value) = value {
            line.push_str(&format!(" {key}={value}"));
        }
    }
    line
}

/// "?" for a value that is there but isn't an id.
fn known(value: Option<&str>) -> Option<String> {
    let value = value.filter(|value| !is_blank(Some(value)))?;
    Some(metadata_id(Some(value)).unwrap_or("?").to_owned())
}

fn list<'a>(values: impl Iterator<Item = Option<&'a str>>) -> Option<String> {
    let ids: Vec<_> = values.filter_map(known).collect();
    if ids.is_empty() {
        return None;
    }
    let shown = ids[..ids.len().min(LISTED)].join(",");
    let more = ids.len().saturating_sub(LISTED);
    Some(if more > 0 {
        format!("{shown},+{more}")
    } else {
        shown
    })
}
