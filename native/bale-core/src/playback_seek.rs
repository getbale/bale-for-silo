//! Source/player clock mapping and seek policy for playback mounts.

use crate::dotnet::{dotnet_max, dotnet_min};

pub(crate) fn finite(value: Option<f64>, allow_negative: bool) -> f64 {
    value
        .filter(|v| v.is_finite() && (allow_negative || *v >= 0.0))
        .unwrap_or(0.0)
}

pub(crate) fn map(position: f64, offset: f64, to_player: bool) -> Option<f64> {
    if !position.is_finite() || position < 0.0 || !offset.is_finite() {
        return None;
    }
    // PlayerForSource adds the negated offset, including its zero sign.
    let mapped = position + if to_player { -offset } else { offset };
    (mapped.is_finite() && mapped >= 0.0).then_some(mapped)
}

pub(crate) fn starting_at(offset: f64, player: f64) -> Option<f64> {
    if player.is_finite() && player > 0.0 {
        Some(offset + player)
    } else {
        None
    }
}

pub(crate) fn resolve_start(
    override_position: Option<f64>,
    session: f64,
    detail: Option<f64>,
) -> f64 {
    if let Some(position) = override_position.filter(|v| v.is_finite() && *v >= 0.0) {
        position
    } else if session.is_finite() && session > 0.0 {
        session
    } else {
        detail.filter(|v| v.is_finite() && *v > 0.0).unwrap_or(0.0)
    }
}

pub(crate) fn player_start(player: f64, override_position: Option<f64>) -> f64 {
    resolve_start(override_position.filter(|v| *v == 0.0), player, None)
}

pub(crate) fn source_start(
    source: f64,
    player: f64,
    request: Option<f64>,
    override_position: Option<f64>,
) -> f64 {
    resolve_start(
        request,
        source,
        Some(player_start(player, override_position)),
    )
}

pub(crate) fn skip_target(origin: f64, duration: Option<f64>, forward: bool) -> f64 {
    let position = dotnet_max(0.0, finite(Some(origin), true));
    let target = dotnet_max(0.0, position + if forward { 30.0 } else { -10.0 });
    match duration {
        Some(end) if end > 0.0 && end.is_finite() => dotnet_min(target, end),
        _ => target,
    }
}

fn valid_source(seconds: f64, duration: Option<f64>) -> bool {
    seconds.is_finite() && seconds >= 0.0 && !duration.is_some_and(|d| d > 0.0 && seconds > d)
}

pub(crate) fn valid_request(seconds: f64, duration: Option<f64>, limit: f64) -> bool {
    valid_source(seconds, duration) && seconds < limit
}

pub(crate) fn player_position(
    seconds: f64,
    offset: f64,
    duration: Option<f64>,
    limit: f64,
) -> Option<f64> {
    if !valid_source(seconds, duration) {
        return None;
    }
    map(seconds, offset, true).filter(|p| *p < limit)
}

pub(crate) struct Plan {
    pub(crate) offset: Option<f64>,
    pub(crate) source_start: Option<f64>,
    pub(crate) duration: Option<f64>,
    pub(crate) window_start: Option<f64>,
    pub(crate) window_end: Option<f64>,
    pub(crate) progressive: bool,
    pub(crate) seek_anywhere: bool,
}

impl Plan {
    pub(crate) fn can_seek(&self, seconds: f64, limit: f64, hls: bool, can_seek: bool) -> bool {
        if self.progressive
            || !can_seek
            || player_position(seconds, finite(self.offset, true), self.duration, limit).is_none()
        {
            return false;
        }
        if self
            .window_start
            .is_some_and(|s| !s.is_finite() || s < 0.0 || seconds < s)
            || self
                .window_end
                .is_some_and(|e| !e.is_finite() || e < 0.0 || seconds > e)
            || matches!((self.window_start, self.window_end), (Some(s), Some(e)) if s > e)
        {
            return false;
        }
        !hls || self.window_start.is_some() && self.window_end.is_some() || self.seek_anywhere
    }

    pub(crate) fn starts_at(&self, seek: f64, limit: f64, hls: bool) -> bool {
        seek.is_finite()
            && seek >= 0.0
            && ((finite(self.source_start, false) - seek).abs() <= 1.0
                || self.can_seek(seek, limit, hls, true))
    }
}

pub(crate) fn needs_native_seek(position: f64, target: f64) -> bool {
    (position - target).abs() > 0.000001
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_both_clocks_and_rejects_overflow() {
        assert_eq!(map(5.0, 30.0, false), Some(35.0));
        assert_eq!(map(35.0, 30.0, true), Some(5.0));
        assert_eq!(map(29.0, 30.0, true), None);
        assert_eq!(map(f64::MAX, f64::MAX, false), None);
        assert_eq!(map(-0.0, 0.0, true).unwrap().to_bits(), (-0.0f64).to_bits());
    }

    #[test]
    fn resolves_start_and_skips() {
        assert_eq!(player_start(5.0, Some(-0.0)).to_bits(), (-0.0f64).to_bits());
        assert_eq!(source_start(0.0, 5.0, Some(f64::NAN), None), 5.0);
        assert_eq!(skip_target(99.0, Some(100.0), true), 100.0);
        assert_eq!(skip_target(99.0, Some(0.0), true), 129.0);
        assert_eq!(skip_target(5.0, None, false), 0.0);
        assert!(valid_request(100.0, Some(100.0), 1000.0));
        assert!(!valid_request(1000.0, None, 1000.0));
    }

    #[test]
    fn checks_windows_and_mount_capability() {
        let mut plan = Plan {
            offset: Some(100.0),
            source_start: Some(100.0),
            duration: Some(200.0),
            window_start: Some(100.0),
            window_end: None,
            progressive: false,
            seek_anywhere: false,
        };
        assert!(plan.starts_at(99.0, 1000.0, true));
        assert!(!plan.starts_at(98.0, 1000.0, true));
        assert!(!plan.can_seek(150.0, 1000.0, true, true));
        assert!(plan.can_seek(150.0, 1000.0, false, true));
        plan.window_end = Some(175.0);
        assert!(plan.can_seek(175.0, 1000.0, true, true));
        assert!(!plan.can_seek(175.0, 1000.0, true, false));
        assert!(!plan.can_seek(176.0, 1000.0, true, true));
        plan.progressive = true;
        assert!(!plan.can_seek(175.0, 1000.0, true, true));
        assert!(!needs_native_seek(0.0, 0.000001));
        assert!(needs_native_seek(0.0, 0.000002));
    }
}
