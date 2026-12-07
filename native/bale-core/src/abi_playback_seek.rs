//! Allocation-free C ABI for seek policy. Mirrors BaleCorePlaybackSeek.cs.

use std::panic::catch_unwind;

use crate::playback_seek::{self as seek, Plan};

#[derive(Clone, Copy, Default)]
#[repr(C)]
pub struct OptionalSeconds {
    value: f64,
    has_value: u8,
}

impl From<OptionalSeconds> for Option<f64> {
    fn from(value: OptionalSeconds) -> Self {
        (value.has_value != 0).then_some(value.value)
    }
}

impl From<Option<f64>> for OptionalSeconds {
    fn from(value: Option<f64>) -> Self {
        Self {
            value: value.unwrap_or(0.0),
            has_value: u8::from(value.is_some()),
        }
    }
}

#[repr(C)]
pub struct SeekPlan {
    offset: OptionalSeconds,
    source_start: OptionalSeconds,
    duration: OptionalSeconds,
    window_start: OptionalSeconds,
    window_end: OptionalSeconds,
    progressive: u8,
    seek_anywhere: u8,
}

impl From<SeekPlan> for Plan {
    fn from(plan: SeekPlan) -> Self {
        Self {
            offset: plan.offset.into(),
            source_start: plan.source_start.into(),
            duration: plan.duration.into(),
            window_start: plan.window_start.into(),
            window_end: plan.window_end.into(),
            progressive: plan.progressive != 0,
            seek_anywhere: plan.seek_anywhere != 0,
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_seek_abi_version() -> u32 {
    1
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_seek_finite(value: OptionalSeconds, allow_negative: u8) -> f64 {
    catch_unwind(|| seek::finite(value.into(), allow_negative != 0)).unwrap_or_default()
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_seek_map(position: f64, offset: f64, to_player: u8) -> OptionalSeconds {
    catch_unwind(|| seek::map(position, offset, to_player != 0).into()).unwrap_or_default()
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_seek_starting_at(offset: f64, player: f64) -> OptionalSeconds {
    catch_unwind(|| seek::starting_at(offset, player).into()).unwrap_or_default()
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_seek_resolve_start(
    override_position: OptionalSeconds,
    session: f64,
    detail: OptionalSeconds,
) -> f64 {
    catch_unwind(|| seek::resolve_start(override_position.into(), session, detail.into()))
        .unwrap_or_default()
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_seek_player_start(
    player: f64,
    override_position: OptionalSeconds,
) -> f64 {
    catch_unwind(|| seek::player_start(player, override_position.into())).unwrap_or_default()
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_seek_source_start(
    source: f64,
    player: f64,
    request: OptionalSeconds,
    override_position: OptionalSeconds,
) -> f64 {
    catch_unwind(|| seek::source_start(source, player, request.into(), override_position.into()))
        .unwrap_or_default()
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_seek_skip_target(
    origin: f64,
    duration: OptionalSeconds,
    forward: u8,
) -> f64 {
    catch_unwind(|| seek::skip_target(origin, duration.into(), forward != 0)).unwrap_or_default()
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_seek_player_position(
    seconds: f64,
    offset: f64,
    duration: OptionalSeconds,
    limit: f64,
) -> OptionalSeconds {
    catch_unwind(|| seek::player_position(seconds, offset, duration.into(), limit).into())
        .unwrap_or_default()
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_seek_can_seek(
    plan: SeekPlan,
    seconds: f64,
    limit: f64,
    hls: u8,
    can_seek: u8,
) -> u8 {
    catch_unwind(|| Plan::from(plan).can_seek(seconds, limit, hls != 0, can_seek != 0) as u8)
        .unwrap_or_default()
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_seek_starts_at(
    plan: SeekPlan,
    seconds: f64,
    limit: f64,
    hls: u8,
) -> u8 {
    catch_unwind(|| Plan::from(plan).starts_at(seconds, limit, hls != 0) as u8).unwrap_or_default()
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_seek_valid_request(
    seconds: f64,
    duration: OptionalSeconds,
    limit: f64,
) -> u8 {
    catch_unwind(|| seek::valid_request(seconds, duration.into(), limit) as u8).unwrap_or_default()
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_seek_needs_native_seek(position: f64, target: f64) -> u8 {
    catch_unwind(|| seek::needs_native_seek(position, target) as u8).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{align_of, offset_of, size_of};

    #[test]
    fn layouts_match_csharp() {
        assert_eq!(size_of::<OptionalSeconds>(), 16);
        assert_eq!(align_of::<OptionalSeconds>(), 8);
        assert_eq!(offset_of!(OptionalSeconds, has_value), 8);
        assert_eq!(size_of::<SeekPlan>(), 88);
        assert_eq!(align_of::<SeekPlan>(), 8);
        assert_eq!(offset_of!(SeekPlan, progressive), 80);
        assert_eq!(offset_of!(SeekPlan, seek_anywhere), 81);
    }
}
