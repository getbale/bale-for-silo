//! bale_gpu's sound output, as native/bale-gpu/include/bale_audio_out.h has it.

/// What an output is opened with.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Format {
    pub kind: u32,
    pub channels: u32,
    pub sample_rate: u32,
    pub container_bits: u32,
    pub valid_bits: u32,
    pub channel_mask: u32,
    pub iec_subtype: u32,
    pub encoded_rate: u32,
    pub encoded_channels: u32,
    pub reserved: [u32; 3],
}

/// What opening did, also when it failed.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct OpenInfo {
    pub step: u32,
    pub hr: i32,
    pub activate_hr: i32,
    pub properties_hr: i32,
    pub format_hr: i32,
    pub initialize_hr: i32,
    pub realign_hr: i32,
    pub activate_ms: u32,
    pub default_period_100ns: i64,
    pub minimum_period_100ns: i64,
    pub period_100ns: i64,
    pub buffer_frames: u32,
    pub ring_frames: u32,
    pub mmcss: u32,
    pub realigned: u32,
    pub path: u32,
    pub offload_hr: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Stats {
    pub status: u32,
    pub error: i32,
    pub buffer_frames: u32,
    pub ring_frames: u32,
    pub queued_frames: u32,
    pub queued_ms: u32,
    pub underruns: u32,
    pub flushes: u32,
    pub frames_written: u64,
    pub frames_rendered: u64,
    pub silence_frames: u64,
    pub events: u64,
    pub device_position_100ns: i64,
    pub device_qpc_100ns: i64,
    pub device_pts_100ns: i64,
    pub sync_error_100ns: i64,
    pub syncs: u32,
    pub syncs_unmeasured: u32,
    pub drop_corrections: u32,
    pub pad_corrections: u32,
    pub dropped_frames: u64,
    pub padded_frames: u64,
    pub path: u32,
    pub reserved: [u32; 5],
}

/// Writing answers this when nothing will play any more.
pub const CLOSED: u32 = u32::MAX;
/// `Stats::status`: what follows are its names, from 0 on.
pub const STATUSES: [&str; 5] = ["stopped", "running", "paused", "device lost", "failed"];
/// `path`, from 0 on.
pub const PATHS: [&str; 3] = ["exclusive", "exclusive offload", "shared offload"];
pub const EXCLUSIVE: u32 = 0;
pub const SHARED_OFFLOAD: u32 = 2;

#[cfg(test)]
mod tests {
    use super::*;

    const HEADER: &str = include_str!("../../../../bale-gpu/include/bale_audio_out.h");

    #[test]
    fn the_numbers_are_the_headers() {
        assert_eq!(size_of::<Format>(), 48);
        assert_eq!(size_of::<OpenInfo>(), 80);
        assert_eq!(size_of::<Stats>(), 152);
        let has = |name: &str, value: &str| {
            let lines = HEADER.lines().map(|line| line.split_whitespace());
            let found = lines.map(|mut words| [words.next(), words.next(), words.next()]);
            let wanted = [Some("#define"), Some(name), Some(value)];
            assert!(found.into_iter().any(|line| line == wanted), "{name}");
        };
        has("BALE_AUDIO_OUT_WRITE_CLOSED", "0xFFFFFFFFu");
        for (value, name) in ["STOPPED", "RUNNING", "PAUSED", "DEVICE_LOST", "FAILED"]
            .iter()
            .enumerate()
        {
            has(
                &format!("BALE_AUDIO_OUT_STATUS_{name}"),
                &format!("{value}u"),
            );
        }
        for (value, name) in ["EXCLUSIVE", "EXCLUSIVE_OFFLOAD", "SHARED_OFFLOAD"]
            .iter()
            .enumerate()
        {
            has(&format!("BALE_AUDIO_OUT_PATH_{name}"), &format!("{value}u"));
        }
    }
}
