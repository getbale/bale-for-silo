//! Ported from `DisplayHdrPolicy` and `DisplayMatchPolicy`: HDMI mode facts in, an index into the
//! supported modes out (never a synthesized HDMI mode).

use std::cmp::Ordering;

use serde::{Deserialize, Serialize};

use crate::dolby_vision7;
use crate::dotnet::{eq_ignore_case, is_blank, lower};
use crate::models::{DisplayMode, HdrCapabilities, PlaybackPlan};

#[derive(Clone, Serialize, Debug, PartialEq)]
pub struct DisplayHdr {
    pub hdr: HdrCapabilities,
    pub evidence: &'static str,
}

/// What the display's modes say of HDR, and the line for the log. `None`: they can't be read, which is as if there were none.
pub fn hdr_of(modes: Option<&[DisplayMode]>) -> (DisplayHdr, String) {
    let modes = modes.unwrap_or_default();
    let is_read = !modes.is_empty();
    let found = from_modes(is_read, modes);
    let count = |has: fn(&DisplayMode) -> bool| modes.iter().filter(|mode| has(mode)).count();
    let line = format!(
        "display HDR: read={} modes={} pq={} metadata={} stereo={} hdr10={}",
        yes(is_read),
        modes.len(),
        count(|mode| mode.smpte2084),
        count(|mode| mode.metadata2086),
        count(|mode| mode.stereo),
        yes(found.hdr.hdr10)
    );
    (found, line)
}

/// As the log has always had it.
fn yes(is: bool) -> &'static str {
    if is { "True" } else { "False" }
}

/// The height of the display's largest mode; `None` when there is none.
pub fn largest_height(modes: &[DisplayMode]) -> Option<i32> {
    let height = modes.iter().map(|mode| mode.height).max()?;
    i32::try_from(height).ok().filter(|height| *height > 0)
}

/// The current mode for the viewer. `is_hdr`: what the display shows now, which a mode that can do HDR doesn't say; `None`
/// when that can't be read.
pub fn mode_text(width: u32, height: u32, refresh_rate: f64, is_hdr: Option<bool>) -> String {
    let rate = crate::playback_stats::labels::trimmed_number(refresh_rate);
    let range = match is_hdr {
        Some(true) => "HDR",
        Some(false) => "SDR",
        None => "HDR/SDR unavailable",
    };
    format!("{width}x{height}@{rate}Hz · {range}")
}

pub fn from_modes(read_succeeded: bool, modes: &[DisplayMode]) -> DisplayHdr {
    // HDR10+, HLG and Dolby Vision are unverified. Xbox Dolby Vision is low-latency DV (profile 5)
    // only; revisit later rather than claiming support from the HDMI flag.
    let hdr10 = read_succeeded && modes.iter().any(|mode| !mode.stereo && mode.smpte2084);
    DisplayHdr {
        hdr: HdrCapabilities {
            hdr10,
            ..HdrCapabilities::default()
        },
        evidence: if read_succeeded { "exact" } else { "unknown" },
    }
}

/// Microsoft's Xbox media guidance excludes 120 Hz; media modes top out at 60 Hz.
fn media_refresh(rate: f64) -> bool {
    rate.is_finite() && rate > 0.0 && rate <= 60.0
}

fn area(mode: &DisplayMode) -> u64 {
    u64::from(mode.width) * u64::from(mode.height)
}

/// LINQ's double ordering for the finite values that reach these sorts.
fn by(a: f64, b: f64) -> Ordering {
    a.partial_cmp(&b).unwrap_or(Ordering::Equal)
}

pub fn pick_hdr10_mode(current: &DisplayMode, modes: &[DisplayMode]) -> Option<usize> {
    if current.width == 0
        || current.height == 0
        || !current.refresh_rate.is_finite()
        || current.refresh_rate <= 0.0
    {
        return None;
    }
    // Keep the current resolution/refresh when possible. Otherwise prefer the smallest resolution
    // that holds it, then the closest refresh; never shrink or enter stereo.
    // HdrDisplayController.kt also prioritizes matching/holding resolution over refresh.
    let mut eligible: Vec<(usize, &DisplayMode)> = modes
        .iter()
        .enumerate()
        .filter(|(_, m)| {
            !m.stereo
                && m.smpte2084
                && m.width >= current.width
                && m.height >= current.height
                && media_refresh(m.refresh_rate)
        })
        .collect();
    // Stable, like OrderBy/ThenBy.
    eligible.sort_by(|(_, a), (_, b)| {
        area(a)
            .cmp(&area(b))
            .then(by(
                (a.refresh_rate - current.refresh_rate).abs(),
                (b.refresh_rate - current.refresh_rate).abs(),
            ))
            .then(b.metadata2086.cmp(&a.metadata2086))
    });
    eligible.first().map(|(index, _)| *index)
}

pub fn requires_hdr10(plan: &PlaybackPlan) -> bool {
    // Direct and remux deliveries preserve the picture; a tone-mapped HLS plan must not inherit the
    // original source's HDR range. Follow the effective output when provided.
    if !matches!(
        plan.delivery.as_deref().map(lower).as_deref(),
        Some("original_http" | "progressive" | "server_remux_progressive")
    ) || eq_ignore_case(
        plan.stream.as_ref().and_then(|s| s.protocol.as_deref()),
        "hls",
    ) {
        return false;
    }
    let recipe_range = plan
        .effective_recipe
        .as_ref()
        .and_then(|r| r.dynamic_range.as_deref());
    let range = if is_blank(recipe_range) {
        plan.source
            .as_ref()
            .and_then(|s| s.dynamic_range.as_deref())
    } else {
        recipe_range
    };
    // The server can also validate HDR10 base-layer playback of HDR10+ / legacy hdr_unknown.
    eq_ignore_case(range.map(str::trim), "hdr10")
        || plan
            .claims
            .as_ref()
            .and_then(|c| c.video.as_ref())
            .and_then(|v| v.hdr10)
            == Some(true)
        || dolby_vision7::requires_base_layer(plan)
}

#[derive(Deserialize)]
pub struct PickModeArgs {
    pub current: DisplayMode,
    pub modes: Vec<DisplayMode>,
    pub video_width: i64,
    pub video_height: i64,
    #[serde(deserialize_with = "crate::dotnet::double")]
    pub frame_rate: f64,
    pub requires_hdr10: bool,
}

/// Content-resolution/refresh selection.
pub fn pick_mode(args: &PickModeArgs) -> Option<usize> {
    let (width, height, rate) = (args.video_width, args.video_height, args.frame_rate);
    if width <= 0 || height <= 0 || !rate.is_finite() || rate <= 0.0 {
        return None;
    }
    // HdrDisplayController.kt: exact resolution, otherwise holding resolutions, otherwise largest.
    // Xbox media modes are at most 60 Hz (Microsoft hevc-xbox); never enter stereo or lose required PQ.
    let eligible: Vec<(usize, &DisplayMode)> = args
        .modes
        .iter()
        .enumerate()
        .filter(|(_, m)| {
            !m.stereo
                && (!args.requires_hdr10 || m.smpte2084)
                && m.width > 0
                && m.height > 0
                && media_refresh(m.refresh_rate)
        })
        .collect();
    let largest = eligible.iter().map(|(_, m)| area(m)).max()?;
    let exact: Vec<_> = eligible
        .iter()
        .filter(|(_, m)| i64::from(m.width) == width && i64::from(m.height) == height)
        .copied()
        .collect();
    let holding: Vec<_> = eligible
        .iter()
        .filter(|(_, m)| i64::from(m.width) >= width && i64::from(m.height) >= height)
        .copied()
        .collect();
    let candidates = if !exact.is_empty() {
        exact
    } else if !holding.is_empty() {
        holding
    } else {
        eligible
            .iter()
            .filter(|(_, m)| area(m) == largest)
            .copied()
            .collect()
    };
    // Apple TV / AetherEngine (owner, 2026-11-17): switch only to a refresh that is a whole multiple of
    // the frame rate, tight enough to tell 23.976 from 24 (0.05%), then within 0.15% (24 fps on a TV
    // that offers 23.976 Hz but not 24 Hz). The smallest multiple wins (24 over 48). With no fit, stay
    // at the refresh closest to the current one: 3:2 pulldown at 59.94 Hz beats 24 fps at 50 Hz.
    let multiple = |mode: &DisplayMode, tolerance: f64| -> Option<f64> {
        let ratio = mode.refresh_rate / rate;
        let whole = ratio.round();
        (whole >= 1.0 && (ratio / whole - 1.0).abs() <= tolerance).then_some(whole)
    };
    let fitting = [0.0005, 0.0015].into_iter().find_map(|tolerance| {
        let fits: Vec<(usize, &DisplayMode, f64)> = candidates
            .iter()
            .filter_map(|&(index, mode)| {
                multiple(mode, tolerance).map(|whole| (index, mode, whole))
            })
            .collect();
        (!fits.is_empty()).then_some(fits)
    });
    // (index, mode, distance): the multiple's distance from the frame rate, or from the current refresh.
    let scored: Vec<(usize, &DisplayMode, f64)> = match fitting {
        Some(fits) => {
            let smallest = fits.iter().map(|f| f.2).fold(f64::INFINITY, f64::min);
            fits.into_iter()
                .filter(|f| f.2 == smallest)
                .map(|(index, mode, whole)| (index, mode, (mode.refresh_rate - rate * whole).abs()))
                .collect()
        }
        None => candidates
            .iter()
            .map(|&(index, mode)| {
                (
                    index,
                    mode,
                    (mode.refresh_rate - args.current.refresh_rate).abs(),
                )
            })
            .collect(),
    };
    let best = scored.iter().map(|s| s.2).min_by(|a, b| by(*a, *b))?;
    // Rates within 0.005 Hz tie (pixel-clock rounding); aspect, area and the current mode break ties.
    let mut tied: Vec<_> = scored.iter().filter(|s| s.2 - best <= 0.005).collect();
    let sixteen_nine = |m: &DisplayMode| u64::from(m.width) * 9 == u64::from(m.height) * 16;
    // HDMI can enumerate several encodings of the same transport; avoid a redundant handshake.
    tied.sort_by(|a, b| {
        sixteen_nine(b.1)
            .cmp(&sixteen_nine(a.1))
            .then(area(b.1).cmp(&area(a.1)))
            .then((*b.1 == args.current).cmp(&(*a.1 == args.current)))
    });
    tied.first().map(|s| s.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mode(width: u32, height: u32) -> DisplayMode {
        DisplayMode {
            width,
            height,
            refresh_rate: 60.0,
            ..DisplayMode::default()
        }
    }

    #[test]
    fn only_a_mode_with_pq_and_without_stereo_claims_hdr10() {
        for (smpte2084, metadata2086, stereo) in [
            (false, false, false),
            (false, true, false),
            (true, false, false),
            (true, true, false),
            (false, false, true),
            (false, true, true),
            (true, false, true),
            (true, true, true),
        ] {
            let has_pq = DisplayMode {
                smpte2084,
                metadata2086,
                stereo,
                ..mode(3840, 2160)
            };
            let hdr10 = smpte2084 && !stereo;
            let expected = DisplayHdr {
                hdr: HdrCapabilities {
                    hdr10,
                    ..HdrCapabilities::default()
                },
                evidence: "exact",
            };
            assert_eq!(hdr_of(Some(&[has_pq])).0, expected);
            // One is enough, whatever the display shows now.
            let found = hdr_of(Some(&[mode(1920, 1080), has_pq]));
            assert_eq!(found.0, expected);
            // A failed read claims nothing, whatever it had found.
            let failed = from_modes(false, &[has_pq]);
            assert_eq!((failed.hdr.hdr10, failed.evidence), (false, "unknown"));
        }
    }

    #[test]
    fn a_display_without_modes_is_unknown() {
        let line = "display HDR: read=False modes=0 pq=0 metadata=0 stereo=0 hdr10=False";
        for modes in [None, Some([].as_slice())] {
            let (found, said) = hdr_of(modes);
            assert_eq!(found.hdr, HdrCapabilities::default());
            assert_eq!((found.evidence, said.as_str()), ("unknown", line));
        }
    }

    #[test]
    fn the_display_is_as_high_as_its_largest_mode() {
        let modes = [mode(1920, 1080), mode(3840, 2160), mode(1280, 720)];
        assert_eq!(largest_height(&modes), Some(2160));
        assert_eq!(largest_height(&modes[..1]), Some(1080));
        assert_eq!(largest_height(&[]), None);
        assert_eq!(largest_height(&[mode(0, 0)]), None);
    }
}
