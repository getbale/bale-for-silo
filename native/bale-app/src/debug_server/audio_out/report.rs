//! What `audio-out-test` says: a line for each step, one for each second that plays, then a result and a summary.

use std::fmt::Write as _;

use bale_core::dotnet::format_fixed;

use super::Options;
use super::abi::{EXCLUSIVE, OpenInfo, PATHS, SHARED_OFFLOAD, STATUSES, Stats};
use super::tone::{SAMPLE_RATE, mask};

pub const SUMMARY: &str = "Summary: ";

/// winerror.h's and audioclient.h's names of what the output answers.
const NAMES: &[(u32, &str)] = &[
    (0x0000_0001, "S_FALSE"),
    (0x8000_4002, "E_NOINTERFACE"),
    (0x8000_4003, "E_POINTER"),
    (0x8000_4005, "E_FAIL"),
    (0x8000_FFFF, "E_UNEXPECTED"),
    (0x8001_0106, "RPC_E_CHANGED_MODE"),
    (0x8004_01F0, "CO_E_NOTINITIALIZED"),
    (0x8007_0005, "E_ACCESSDENIED"),
    (0x8007_0006, "E_HANDLE"),
    (0x8007_000E, "E_OUTOFMEMORY"),
    (0x8007_0057, "E_INVALIDARG"),
    (0x8007_007F, "HRESULT_FROM_WIN32(ERROR_PROC_NOT_FOUND)"),
    (0x8007_0490, "E_NOT_SET"),
    (0x8007_05B4, "HRESULT_FROM_WIN32(ERROR_TIMEOUT)"),
    (0x8889_0001, "AUDCLNT_E_NOT_INITIALIZED"),
    (0x8889_0002, "AUDCLNT_E_ALREADY_INITIALIZED"),
    (0x8889_0003, "AUDCLNT_E_WRONG_ENDPOINT_TYPE"),
    (0x8889_0004, "AUDCLNT_E_DEVICE_INVALIDATED"),
    (0x8889_0005, "AUDCLNT_E_NOT_STOPPED"),
    (0x8889_0006, "AUDCLNT_E_BUFFER_TOO_LARGE"),
    (0x8889_0007, "AUDCLNT_E_OUT_OF_ORDER"),
    (0x8889_0008, "AUDCLNT_E_UNSUPPORTED_FORMAT"),
    (0x8889_0009, "AUDCLNT_E_INVALID_SIZE"),
    (0x8889_000A, "AUDCLNT_E_DEVICE_IN_USE"),
    (0x8889_000B, "AUDCLNT_E_BUFFER_OPERATION_PENDING"),
    (0x8889_000C, "AUDCLNT_E_THREAD_NOT_REGISTERED"),
    (0x8889_000E, "AUDCLNT_E_EXCLUSIVE_MODE_NOT_ALLOWED"),
    (0x8889_000F, "AUDCLNT_E_ENDPOINT_CREATE_FAILED"),
    (0x8889_0010, "AUDCLNT_E_SERVICE_NOT_RUNNING"),
    (0x8889_0011, "AUDCLNT_E_EVENTHANDLE_NOT_EXPECTED"),
    (0x8889_0012, "AUDCLNT_E_EXCLUSIVE_MODE_ONLY"),
    (0x8889_0013, "AUDCLNT_E_BUFDURATION_PERIOD_NOT_EQUAL"),
    (0x8889_0014, "AUDCLNT_E_EVENTHANDLE_NOT_SET"),
    (0x8889_0015, "AUDCLNT_E_INCORRECT_BUFFER_SIZE"),
    (0x8889_0016, "AUDCLNT_E_BUFFER_SIZE_ERROR"),
    (0x8889_0017, "AUDCLNT_E_CPUUSAGE_EXCEEDED"),
    (0x8889_0018, "AUDCLNT_E_BUFFER_ERROR"),
    (0x8889_0019, "AUDCLNT_E_BUFFER_SIZE_NOT_ALIGNED"),
    (0x8889_0020, "AUDCLNT_E_INVALID_DEVICE_PERIOD"),
    (0x8889_0026, "AUDCLNT_E_RESOURCES_INVALIDATED"),
];

pub fn hr(code: i32) -> String {
    let named = NAMES.iter().find(|(known, _)| *known == code as u32);
    match named {
        _ if code == 0 => "S_OK".to_owned(),
        Some((_, name)) => format!("{name} (0x{code:08X})"),
        None => format!("0x{code:08X}"),
    }
}

/// By its name, and one that is newer than the names by its number.
fn named(names: &[&str], kind: &str, value: u32) -> String {
    let name = names.get(value as usize);
    name.map_or_else(|| format!("{kind} {value}"), |name| (*name).to_owned())
}

pub fn step(step: u32) -> String {
    let names = [
        "done",
        "arguments",
        "mmdevapi.dll",
        "render thread",
        "default render id",
        "activation",
        "IsFormatSupported",
        "Initialize",
        "event/buffer/clock",
        "output table",
    ];
    named(&names, "step", step)
}

fn status(status: u32) -> String {
    named(&STATUSES, "status", status)
}

/// With what ended it.
fn ended(stats: &Stats) -> String {
    let error = if stats.error == 0 {
        String::new()
    } else {
        format!(" {}", hr(stats.error))
    };
    status(stats.status) + &error
}

fn path(path: u32) -> String {
    named(&PATHS, "path", path)
}

fn mmcss(mmcss: u32) -> String {
    let names = [
        "normal priority (avrt.dll not loaded)",
        "MMCSS Pro Audio",
        "normal priority (AvSetMmThreadCharacteristicsW refused)",
    ];
    named(&names, "mmcss", mmcss)
}

/// 100 ns as milliseconds.
fn ms(hns: i64) -> String {
    format_fixed(hns as f64 / 10_000.0, 3)
}

pub fn header(options: &Options) -> String {
    let Options {
        seconds,
        hz,
        channels,
        ..
    } = options;
    format!(
        "Audio output test: exclusive WASAPI (offload fallbacks), PCM {channels} ch {SAMPLE_RATE} Hz 32-bit (24 valid) mask \
         0x{:X}, {hz} Hz tone on front L/R at -18 dBFS, {seconds} s, synced to a wall-clock video position\n",
        mask(*channels)
    )
}

/// The interface's own sounds may hold a stream on the output, which an exclusive one doesn't get
/// then. None: the interface has no sounds.
pub fn ui_sounds(state: Option<&str>, is_switched_off: bool) -> String {
    let Some(state) = state else {
        return "App: no XAML UI sounds\n".to_owned();
    };
    let switched = if is_switched_off {
        ", switched Off for this run"
    } else {
        ""
    };
    format!("App: XAML UI sounds (ElementSoundPlayer.State) {state}{switched}\n")
}

/// What opening answered, and each step that it came to.
pub fn open(code: i32, id: u32, info: &OpenInfo) -> String {
    let reached = |at: u32| info.step == 0 || info.step >= at;
    let mut text = format!("Create: {}", hr(code));
    if code >= 0 {
        _ = write!(text, " id={id}");
    } else {
        _ = write!(text, " at {}", step(info.step));
    }
    if reached(5) {
        _ = write!(text, "; activation {}", hr(info.activate_hr));
    }
    if reached(6) {
        _ = write!(
            text,
            " in {} ms, Movie category {}, IsFormatSupported {}",
            info.activate_ms,
            hr(info.properties_hr),
            hr(info.format_hr)
        );
    }
    if reached(7) {
        _ = write!(text, ", Initialize {}", hr(info.initialize_hr));
    }
    if info.realigned != 0 {
        _ = write!(text, ", re-aligned Initialize {}", hr(info.realign_hr));
    }
    // Offload is tried only after a plain exclusive output was refused.
    if info.path != EXCLUSIVE || info.offload_hr != 0 {
        _ = write!(
            text,
            ", exclusive offload Initialize {}",
            hr(info.offload_hr)
        );
    }
    if info.path == SHARED_OFFLOAD {
        _ = write!(text, ", shared offload Initialize {}", hr(code.min(0)));
    }
    if reached(7) {
        _ = write!(text, "; path {}", path(info.path));
    }
    text.push('\n');
    if info.default_period_100ns != 0 {
        text += &device(info);
    }
    text
}

fn device(info: &OpenInfo) -> String {
    let default = ms(info.default_period_100ns);
    let minimum = ms(info.minimum_period_100ns);
    let mut text = format!("Device: period default {default} ms, minimum {minimum} ms");
    if info.step == 0 {
        let frames = info.ring_frames;
        _ = write!(
            text,
            "; initialized {} ms, buffer {} frames; ring {frames} frames ({} ms); render thread {}",
            ms(info.period_100ns),
            info.buffer_frames,
            u64::from(frames) * 1000 / u64::from(SAMPLE_RATE),
            mmcss(info.mmcss)
        );
    }
    text.push('\n');
    text
}

pub fn second(seconds: f64, stats: &Stats) -> String {
    format!(
        "  t={} s: {}, device {} ms, queued {} ms, underruns {}, sync error {} ms ({} syncs), drops {}, pads {}\n",
        format_fixed(seconds, 1),
        status(stats.status),
        ms(stats.device_position_100ns),
        stats.queued_ms,
        stats.underruns,
        ms(stats.sync_error_100ns),
        stats.syncs,
        stats.drop_corrections,
        stats.pad_corrections
    )
}

/// The device's clock against the performance counter between two readings of one stream, in millionths: above zero, the sound
/// runs fast. None without two readings that differ, or when the stream was flushed between them.
pub fn drift(first: &Stats, last: &Stats) -> Option<f64> {
    let wall = last.device_qpc_100ns - first.device_qpc_100ns;
    if first.device_qpc_100ns <= 0 || wall <= 0 || first.flushes != last.flushes {
        return None;
    }
    let device = last.device_position_100ns - first.device_position_100ns;
    Some((device - wall) as f64 / wall as f64 * 1e6)
}

fn ppm(drift: Option<f64>) -> String {
    let Some(drift) = drift else {
        return "unavailable".to_owned();
    };
    let text = format_fixed(drift.abs(), 1);
    let sign = match text.as_str() {
        "0.0" => "",
        _ if drift < 0.0 => "-",
        _ => "+",
    };
    format!("{sign}{text} ppm")
}

/// How it went: `wall` since the start, and what the feeder counted.
pub fn result(last: &Stats, drift: Option<f64>, wall_100ns: i64, fed: u64, full: u32) -> String {
    format!(
        "Result: {fed} frames fed ({} taken by the ring, {full} full answers), {} rendered in {} periods; device clock {} ms after \
         {} ms of wall time since start (includes the start latency), drift {}; underruns {} ({} silent frames); sync {} \
         measured, {} unmeasured, last error {} ms, drops {} ({} frames), pads {} ({} frames); status {}\n",
        last.frames_written,
        last.frames_rendered,
        last.events,
        ms(last.device_position_100ns),
        ms(wall_100ns),
        ppm(drift),
        last.underruns,
        last.silence_frames,
        last.syncs,
        last.syncs_unmeasured,
        ms(last.sync_error_100ns),
        last.drop_corrections,
        last.dropped_frames,
        last.pad_corrections,
        last.padded_frames,
        ended(last)
    )
}

pub fn summary(last: &Stats, drift: Option<f64>) -> String {
    format!(
        "{SUMMARY}played; status {}, underruns {}, drift {}, sync error {} ms, drops {}, pads {}\n",
        ended(last),
        last.underruns,
        ppm(drift),
        ms(last.sync_error_100ns),
        last.drop_corrections,
        last.pad_corrections
    )
}

pub fn not_played(reason: &str) -> String {
    format!("{SUMMARY}not played ({reason})\n")
}

/// What a report's summary says, for the log.
pub fn summary_of(report: &str) -> &str {
    let mut lines = report.split('\n');
    let summary = lines.find_map(|line| line.strip_prefix(SUMMARY));
    summary.unwrap_or("no summary")
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOT_ALLOWED: i32 = 0x8889_000E_u32 as i32;
    const IN_USE: i32 = 0x8889_000A_u32 as i32;
    const UNSUPPORTED: i32 = 0x8889_0008_u32 as i32;

    #[test]
    fn a_code_has_its_name() {
        for (code, name) in [
            (0_u32, "S_OK"),
            (1, "S_FALSE (0x00000001)"),
            (
                0x8889_000E,
                "AUDCLNT_E_EXCLUSIVE_MODE_NOT_ALLOWED (0x8889000E)",
            ),
            (
                0x8889_0019,
                "AUDCLNT_E_BUFFER_SIZE_NOT_ALIGNED (0x88890019)",
            ),
            (0x8007_0006, "E_HANDLE (0x80070006)"),
            (0x8889_00FF, "0x888900FF"),
        ] {
            assert_eq!(hr(code as i32), name);
        }
        assert_eq!([step(6), step(12)], ["IsFormatSupported", "step 12"]);
        assert_eq!([status(3), status(9)], ["device lost", "status 9"]);
        assert_eq!([path(2), path(3)], ["shared offload", "path 3"]);
        assert_eq!(
            mmcss(2),
            "normal priority (AvSetMmThreadCharacteristicsW refused)"
        );
        assert_eq!(mmcss(3), "mmcss 3");
    }

    #[test]
    fn the_steps_after_the_last_are_left_out() {
        let refused = |step, code| OpenInfo {
            step,
            hr: code,
            ..OpenInfo::default()
        };
        let info = OpenInfo {
            activate_ms: 6,
            format_hr: NOT_ALLOWED,
            ..refused(6, NOT_ALLOWED)
        };
        assert_eq!(
            open(info.hr, 0, &info),
            "Create: AUDCLNT_E_EXCLUSIVE_MODE_NOT_ALLOWED (0x8889000E) at IsFormatSupported; activation S_OK in 6 ms, Movie \
             category S_OK, IsFormatSupported AUDCLNT_E_EXCLUSIVE_MODE_NOT_ALLOWED (0x8889000E)\n"
        );
        let info = refused(1, 0x8007_0057_u32 as i32);
        assert_eq!(
            open(info.hr, 0, &info),
            "Create: E_INVALIDARG (0x80070057) at arguments\n"
        );
        let info = OpenInfo {
            initialize_hr: IN_USE,
            ..refused(7, IN_USE)
        };
        let end = ", IsFormatSupported S_OK, Initialize AUDCLNT_E_DEVICE_IN_USE (0x8889000A); path exclusive\n";
        assert!(open(info.hr, 0, &info).ends_with(end));
    }

    /// The console's case: exclusive refused, with offload too, and shared with offload opened.
    #[test]
    fn the_paths_that_were_tried_are_told() {
        let mut info = OpenInfo {
            initialize_hr: UNSUPPORTED,
            offload_hr: UNSUPPORTED,
            path: SHARED_OFFLOAD,
            ..OpenInfo::default()
        };
        let end = ", Initialize AUDCLNT_E_UNSUPPORTED_FORMAT (0x88890008), exclusive offload Initialize \
                   AUDCLNT_E_UNSUPPORTED_FORMAT (0x88890008), shared offload Initialize S_OK; path shared offload\n";
        assert!(open(0, 2, &info).ends_with(end));
        (info.realigned, info.path) = (1, 1);
        let end = ", re-aligned Initialize S_OK, exclusive offload Initialize AUDCLNT_E_UNSUPPORTED_FORMAT (0x88890008); \
                   path exclusive offload\n";
        assert!(open(0, 2, &info).ends_with(end));
    }

    #[test]
    fn an_open_output_says_what_the_device_is() {
        let mut info = OpenInfo {
            default_period_100ns: 100_000,
            minimum_period_100ns: 30_000,
            period_100ns: 100_000,
            buffer_frames: 480,
            ring_frames: 24_000,
            mmcss: 1,
            ..OpenInfo::default()
        };
        assert_eq!(
            open(0, 1, &info),
            "Create: S_OK id=1; activation S_OK in 0 ms, Movie category S_OK, IsFormatSupported S_OK, Initialize S_OK; path \
             exclusive\nDevice: period default 10.000 ms, minimum 3.000 ms; initialized 10.000 ms, buffer 480 frames; ring \
             24000 frames (500 ms); render thread MMCSS Pro Audio\n"
        );
        info.step = 7;
        let end = "\nDevice: period default 10.000 ms, minimum 3.000 ms\n";
        assert!(open(IN_USE, 0, &info).ends_with(end));
    }

    #[test]
    fn the_drift_is_between_two_readings() {
        let first = Stats {
            device_position_100ns: 10_000_000,
            device_qpc_100ns: 500_000_000,
            ..Stats::default()
        };
        // 50 us more than the second that passed.
        let last = Stats {
            device_position_100ns: 20_000_500,
            device_qpc_100ns: 510_000_000,
            ..Stats::default()
        };
        assert_eq!(ppm(drift(&first, &last)), "+50.0 ppm");
        assert_eq!(drift(&Stats::default(), &last), None);
        assert_eq!(drift(&first, &first), None);
        let flushed = Stats { flushes: 1, ..last };
        assert_eq!(drift(&first, &flushed), None);
        assert_eq!(ppm(None), "unavailable");
        let near_nothing = [0.04, -0.04, 0.05, -0.25];
        let texts = ["0.0 ppm", "0.0 ppm", "+0.1 ppm", "-0.3 ppm"];
        assert_eq!(near_nothing.map(|drift| ppm(Some(drift))), texts);
    }

    #[test]
    fn the_end_is_told_twice() {
        let last = Stats {
            status: 1,
            underruns: 2,
            sync_error_100ns: -12_340,
            ..Stats::default()
        };
        assert_eq!(
            summary(&last, Some(-3.04)),
            "Summary: played; status running, underruns 2, drift -3.0 ppm, sync error -1.234 ms, drops 0, pads 0\n"
        );
        let lost = Stats {
            status: 3,
            error: 0x8889_0004_u32 as i32,
            frames_written: 5,
            frames_rendered: 6,
            events: 7,
            device_position_100ns: 80_000,
            silence_frames: 9,
            syncs: 10,
            syncs_unmeasured: 11,
            drop_corrections: 12,
            dropped_frames: 13,
            pad_corrections: 14,
            padded_frames: 15,
            ..last
        };
        assert_eq!(
            result(&lost, None, 90_005, 16, 17),
            "Result: 16 frames fed (5 taken by the ring, 17 full answers), 6 rendered in 7 periods; device clock 8.000 ms after \
             9.001 ms of wall time since start (includes the start latency), drift unavailable; underruns 2 (9 silent frames); \
             sync 10 measured, 11 unmeasured, last error -1.234 ms, drops 12 (13 frames), pads 14 (15 frames); status device \
             lost AUDCLNT_E_DEVICE_INVALIDATED (0x88890004)\n"
        );
    }
}
