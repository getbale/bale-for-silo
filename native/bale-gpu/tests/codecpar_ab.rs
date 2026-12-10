//! Opt-in A/B of `bale_codecpar_video` against ffprobe, through the C exports:
//! `BALE_CODECPAR_AB_DIRS=<dir>[:<dir>...] cargo nextest run --run-ignored all codecpar_ab`, with every file in
//! those directories a test clip (MKV/WebM, non-fragmented MP4, raw `.h264`/`.hevc`; `.ts` is skipped: no TS
//! reader here). A small test-only container walker (`codecpar_ab/container.rs`) fills `BaleContainerVideo` and
//! picks the first keyframe, as the wrapper's seam and later bale_demux do. Per file, every field ffprobe or we
//! report is compared (ffprobe's names; stream side data and the first frame's side data); the known FFmpeg
//! conventions listed in `expected` are reported but not counted as differences. With `BALE_CODECPAR_AB_DPB` set
//! to a build of the wrapper's `D3D11DecoderPoolSize` walkers (`<tool> h264|hevc <sps hex>` prints the DPB),
//! `dpb_size` is also compared with it on every H.264/HEVC file. The test fails on any unexplained difference.
#![cfg(not(windows))]

#[path = "codecpar_ab/container.rs"]
mod container;

use bale_gpu::codecpar::*;
use container::Track;
use std::collections::BTreeMap;
use std::process::Command;

type Fields = BTreeMap<String, String>;

fn primaries_name(v: u8) -> &'static str {
    match v {
        1 => "bt709",
        4 => "bt470m",
        5 => "bt470bg",
        6 => "smpte170m",
        7 => "smpte240m",
        8 => "film",
        9 => "bt2020",
        10 => "smpte428",
        11 => "smpte431",
        12 => "smpte432",
        22 => "jedec-p22",
        _ => "unknown",
    }
}

fn transfer_name(v: u8) -> &'static str {
    match v {
        1 => "bt709",
        4 => "gamma22",
        5 => "gamma28",
        6 => "smpte170m",
        7 => "smpte240m",
        8 => "linear",
        9 => "log100",
        10 => "log316",
        11 => "iec61966-2-4",
        12 => "bt1361e",
        13 => "iec61966-2-1",
        14 => "bt2020-10",
        15 => "bt2020-12",
        16 => "smpte2084",
        17 => "smpte428",
        18 => "arib-std-b67",
        _ => "unknown",
    }
}

fn matrix_name(v: u8) -> &'static str {
    match v {
        0 => "gbr",
        1 => "bt709",
        4 => "fcc",
        5 => "bt470bg",
        6 => "smpte170m",
        7 => "smpte240m",
        8 => "ycgco",
        9 => "bt2020nc",
        10 => "bt2020c",
        11 => "smpte2085",
        12 => "chroma-derived-nc",
        13 => "chroma-derived-c",
        14 => "ictcp",
        _ => "unknown",
    }
}

fn chroma_location_name(v: u8) -> &'static str {
    [
        "unspecified",
        "left",
        "center",
        "topleft",
        "top",
        "bottomleft",
        "bottom",
    ]
    .get(usize::from(v))
    .copied()
    .unwrap_or("unspecified")
}

fn field_order_name(v: u8) -> &'static str {
    ["unknown", "progressive", "tt", "bb", "tb", "bt"]
        .get(usize::from(v))
        .copied()
        .unwrap_or("unknown")
}

fn profile_name(codec: u32, p: i32) -> String {
    match codec {
        CODEC_H264 => match p {
            0x242 => "Constrained Baseline".into(),
            66 => "Baseline".into(),
            77 => "Main".into(),
            88 => "Extended".into(),
            100 => "High".into(),
            110 => "High 10".into(),
            0x86E => "High 10 Intra".into(),
            122 => "High 4:2:2".into(),
            0x87A => "High 4:2:2 Intra".into(),
            244 => "High 4:4:4 Predictive".into(),
            0x8F4 => "High 4:4:4 Intra".into(),
            44 => "CAVLC 4:4:4".into(),
            x => format!("idc {x}"),
        },
        CODEC_HEVC => match p {
            1 => "Main".into(),
            2 => "Main 10".into(),
            3 => "Main Still Picture".into(),
            4 => "Rext".into(),
            x => format!("idc {x}"),
        },
        CODEC_AV1 => ["Main", "High", "Professional"]
            .get(p as usize)
            .map_or("?".into(), |s| s.to_string()),
        CODEC_VP9 => format!("Profile {p}"),
        CODEC_MPEG2 => match p {
            1 => "High".into(),
            2 => "Spatially Scalable".into(),
            3 => "SNR Scalable".into(),
            4 => "Main".into(),
            5 => "Simple".into(),
            _ => "?".into(),
        },
        _ => "?".into(),
    }
}

fn codec_of(track: &Track) -> Option<(u32, &'static str)> {
    Some(match track.codec.as_str() {
        "V_MPEG4/ISO/AVC" | "avc1" | "avc3" => (CODEC_H264, "h264"),
        "V_MPEGH/ISO/HEVC" | "hvc1" | "hev1" | "dvh1" | "dvhe" => (CODEC_HEVC, "hevc"),
        "V_AV1" | "av01" => (CODEC_AV1, "av1"),
        "V_VP9" | "vp09" => (CODEC_VP9, "vp9"),
        "V_MPEG2" | "mp2v" => (CODEC_MPEG2, "mpeg2video"),
        _ => return None,
    })
}

fn gcd(a: u64, b: u64) -> u64 {
    if b == 0 { a } else { gcd(b, a % b) }
}

/// Reduces into u32s (scaling down a ratio that still does not fit; the A/B compares frame rates to 1e-3).
fn fit(n: u64, d: u64) -> (u32, u32) {
    let g = gcd(n, d).max(1);
    let (mut n, mut d) = (n / g, d / g);
    while n > u64::from(u32::MAX) || d > u64::from(u32::MAX) {
        n >>= 1;
        d >>= 1;
    }
    (n as u32, d as u32)
}

/// The container side as the wrapper's seam fills it.
fn container_video(t: &Track, codec: u32) -> BaleContainerVideo {
    let mut c = BaleContainerVideo {
        codec,
        width: t.width,
        height: t.height,
        ..Default::default()
    };
    if let Some((h, v)) = t.pasp {
        (c.sar_num, c.sar_den) = fit(u64::from(h), u64::from(v));
    } else if let Some((dw, dh)) = t.display
        && t.width > 0
        && t.height > 0
    {
        (c.sar_num, c.sar_den) = fit(
            u64::from(dw) * u64::from(t.height),
            u64::from(dh) * u64::from(t.width),
        );
    }
    if let Some((n, d)) = t.frame_rate {
        (c.frame_rate_num, c.frame_rate_den) = fit(n, d);
    }
    let byte = |v: Option<u64>| v.map_or(UNSET, |v| v.min(254) as u8);
    c.primaries = byte(t.primaries);
    c.transfer = byte(t.transfer);
    c.matrix = byte(t.matrix);
    c.range = byte(t.range);
    if let Some((h, v)) = t.chroma_siting {
        (c.chroma_siting_h, c.chroma_siting_v) = (h as u8, v as u8);
    }
    c.flag_interlaced = byte(t.flag_interlaced);
    c.field_order = byte(t.field_order);
    if let Some((p, max, min)) = &t.mastering {
        c.has_mastering = 1;
        for (dst, v) in c.mastering_primaries.iter_mut().zip(p) {
            *dst = (v / 0.00002).round() as u16;
        }
        c.mastering_max = (max * 10_000.0).round() as u32;
        c.mastering_min = (min * 10_000.0).round() as u32;
    }
    if let Some((cll, fall)) = t.cll {
        c.has_cll = 1;
        (c.max_cll, c.max_fall) = (cll as u16, fall as u16);
    }
    if let Some(rec) = &t.dovi {
        c.dovi_record = rec.as_ptr();
        c.dovi_record_size = rec.len() as u64;
    }
    c
}

fn put(o: &mut Fields, k: &str, v: impl ToString) {
    o.insert(k.to_string(), v.to_string());
}

fn mastering(o: &mut Fields, prefix: &str, p: &[u16; 8], max: u32, min: u32) {
    let names = [
        "red_x",
        "red_y",
        "green_x",
        "green_y",
        "blue_x",
        "blue_y",
        "white_point_x",
        "white_point_y",
    ];
    for (n, v) in names.iter().zip(p) {
        put(
            o,
            &format!("{prefix}.{n}"),
            format!("{:.5}", f64::from(*v) * 0.00002),
        );
    }
    put(
        o,
        &format!("{prefix}.max_luminance"),
        format!("{:.4}", f64::from(max) * 0.0001),
    );
    put(
        o,
        &format!("{prefix}.min_luminance"),
        format!("{:.4}", f64::from(min) * 0.0001),
    );
}

fn pix_fmt(v: &BaleVideoParams) -> String {
    let base = match v.chroma_format {
        0 => {
            return if v.bit_depth > 8 {
                format!("gray{}le", v.bit_depth)
            } else {
                "gray".into()
            };
        }
        1 => "yuv420p",
        2 => "yuv422p",
        _ => "yuv444p",
    };
    if v.bit_depth > 8 {
        format!("{base}{}le", v.bit_depth)
    } else if v.full_range_pix_fmt == 1 {
        base.replacen("yuv", "yuvj", 1)
    } else {
        base.into()
    }
}

/// Our side in ffprobe's names, from the C export's output (plus the container-only display matrix, which stays a
/// demuxer field).
fn ours(t: &Track, name: &str, v: &BaleVideoParams, code: i32) -> Fields {
    let mut o = Fields::new();
    put(&mut o, "codec_name", name);
    if code != OK {
        put(&mut o, "error", code);
        return o;
    }
    let ok = |bit: u32| v.valid & bit != 0;
    put(&mut o, "profile", profile_name(v.codec, v.profile));
    if ok(VP_LEVEL) {
        put(&mut o, "level", v.level);
    }
    put(&mut o, "width", v.width);
    put(&mut o, "height", v.height);
    put(
        &mut o,
        "color_range",
        ["unknown", "tv", "pc"]
            .get(usize::from(v.range))
            .copied()
            .unwrap_or("unknown"),
    );
    put(&mut o, "color_primaries", primaries_name(v.primaries));
    put(&mut o, "color_transfer", transfer_name(v.transfer));
    put(&mut o, "color_space", matrix_name(v.matrix));
    put(
        &mut o,
        "chroma_location",
        chroma_location_name(v.chroma_location),
    );
    put(&mut o, "bits_per_raw_sample", v.bit_depth);
    put(&mut o, "pix_fmt", pix_fmt(v));
    put(&mut o, "field_order", field_order_name(v.field_order));
    if ok(VP_SAR) {
        put(
            &mut o,
            "sample_aspect_ratio",
            format!("{}:{}", v.sar_num, v.sar_den),
        );
    }
    if ok(VP_FRAME_RATE) {
        put(
            &mut o,
            "avg_frame_rate",
            format!("{}/{}", v.frame_rate_num, v.frame_rate_den),
        );
    }
    if ok(VP_REORDER) {
        put(&mut o, "has_b_frames", v.reorder_frames);
    }
    if let Some(r) = t.rotation {
        put(&mut o, "display.rotation", r);
    }
    if v.has_mastering != 0 {
        mastering(
            &mut o,
            "mastering",
            &v.mastering_primaries,
            v.mastering_max,
            v.mastering_min,
        );
    }
    if v.has_cll != 0 {
        put(&mut o, "cll.max_content", v.max_cll);
        put(&mut o, "cll.max_average", v.max_fall);
    }
    if v.first_frame_has_mastering != 0 {
        mastering(
            &mut o,
            "frame.mastering",
            &v.first_frame_mastering_primaries,
            v.first_frame_mastering_max,
            v.first_frame_mastering_min,
        );
    }
    if v.first_frame_has_cll != 0 {
        put(&mut o, "frame.cll.max_content", v.first_frame_max_cll);
        put(&mut o, "frame.cll.max_average", v.first_frame_max_fall);
    }
    if v.has_dovi != 0 {
        put(&mut o, "dovi.dv_version_major", v.dv_version_major);
        put(&mut o, "dovi.dv_version_minor", v.dv_version_minor);
        put(&mut o, "dovi.dv_profile", v.dv_profile);
        put(&mut o, "dovi.dv_level", v.dv_level);
        put(&mut o, "dovi.rpu_present_flag", v.dv_rpu_present);
        put(&mut o, "dovi.el_present_flag", v.dv_el_present);
        put(&mut o, "dovi.bl_present_flag", v.dv_bl_present);
        put(
            &mut o,
            "dovi.dv_bl_signal_compatibility_id",
            v.dv_bl_compat_id,
        );
    }
    o
}

/// ffprobe `-of flat` lines into key -> unquoted value.
fn flat(args: &[&str], path: &str) -> Fields {
    let out = Command::new("ffprobe")
        .args(["-v", "error", "-select_streams", "v:0"])
        .args(args)
        .args(["-of", "flat", path])
        .output()
        .expect("ffprobe");
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.to_string(), v.trim_matches('"').to_string()))
        .collect()
}

const KEYS: [&str; 16] = [
    "codec_name",
    "profile",
    "level",
    "width",
    "height",
    "sample_aspect_ratio",
    "avg_frame_rate",
    "field_order",
    "color_range",
    "color_space",
    "color_transfer",
    "color_primaries",
    "chroma_location",
    "bits_per_raw_sample",
    "pix_fmt",
    "has_b_frames",
];
const MASTERING: [&str; 10] = [
    "red_x",
    "red_y",
    "green_x",
    "green_y",
    "blue_x",
    "blue_y",
    "white_point_x",
    "white_point_y",
    "max_luminance",
    "min_luminance",
];
const DOVI: [&str; 8] = [
    "dv_version_major",
    "dv_version_minor",
    "dv_profile",
    "dv_level",
    "rpu_present_flag",
    "el_present_flag",
    "bl_present_flag",
    "dv_bl_signal_compatibility_id",
];

/// Side data entries under `prefix` (`streams.stream.0.side_data_list.side_data.N.`).
fn side_data(f: &Fields, prefix: &str, out: &mut Fields, frame: bool) {
    for i in 0..16 {
        let p = format!("{prefix}{i}.");
        let Some(kind) = f.get(&format!("{p}side_data_type")) else {
            break;
        };
        let get = |k: &str| f.get(&format!("{p}{k}")).cloned();
        let tag = if frame { "frame." } else { "" };
        match kind.as_str() {
            "Mastering display metadata" => {
                for k in MASTERING {
                    if let Some(v) = get(k) {
                        out.insert(format!("{tag}mastering.{k}"), v);
                    }
                }
            }
            "Content light level metadata" => {
                out.insert(
                    format!("{tag}cll.max_content"),
                    get("max_content").unwrap_or_default(),
                );
                out.insert(
                    format!("{tag}cll.max_average"),
                    get("max_average").unwrap_or_default(),
                );
            }
            "Display Matrix" if !frame => {
                let r: f64 = get("rotation").and_then(|v| v.parse().ok()).unwrap_or(0.0);
                out.insert("display.rotation".into(), r.to_string());
            }
            "DOVI configuration record" if !frame => {
                for k in DOVI {
                    out.insert(format!("dovi.{k}"), get(k).unwrap_or_default());
                }
            }
            _ => {}
        }
    }
}

fn probe(path: &str) -> Fields {
    let s = flat(&["-show_streams"], path);
    let mut out = Fields::new();
    for k in KEYS {
        out.insert(
            k.into(),
            s.get(&format!("streams.stream.0.{k}"))
                .cloned()
                .unwrap_or_else(|| "N/A".into()),
        );
    }
    if path.ends_with(".h264") || path.ends_with(".hevc") {
        out.insert("_raw".into(), "1".into());
    }
    side_data(
        &s,
        "streams.stream.0.side_data_list.side_data.",
        &mut out,
        false,
    );
    let f = flat(
        &[
            "-read_intervals",
            "%+#1",
            "-show_frames",
            "-show_entries",
            "frame=side_data_list",
        ],
        path,
    );
    side_data(
        &f,
        "frames.frame.0.side_data_list.side_data.",
        &mut out,
        true,
    );
    out
}

fn number(s: &str) -> Option<f64> {
    match s.split_once(['/', ':']) {
        Some((a, b)) => Some(a.parse::<f64>().ok()? / b.parse::<f64>().ok()?),
        None => s.parse().ok(),
    }
}

const UNSET_NAMES: [&str; 4] = ["N/A", "-", "unknown", "unspecified"];

fn same(k: &str, a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    if (k.starts_with("color_") || k == "chroma_location")
        && UNSET_NAMES.contains(&a)
        && UNSET_NAMES.contains(&b)
    {
        return true;
    }
    let unit = ["-", "1:1", "N/A", "0:1"];
    if k == "sample_aspect_ratio" && unit.contains(&a) && unit.contains(&b) {
        return true;
    }
    let (Some(x), Some(y)) = (number(a), number(b)) else {
        return false;
    };
    if k.contains("mastering") {
        return (x - y).abs() < 2e-4 * y.abs().max(1.0);
    }
    match k {
        "display.rotation" | "sample_aspect_ratio" => x == y,
        "avg_frame_rate" => (x - y).abs() < 1e-3 * y,
        _ => false,
    }
}

/// FFmpeg conventions that differ on purpose (see include/bale_codecpar.h).
fn expected(k: &str, a: &str, b: &str, r: &Fields) -> Option<&'static str> {
    let c = r.get("codec_name").map(String::as_str);
    if k == "bits_per_raw_sample" && b == "N/A" && c != Some("h264") {
        return Some("FFmpeg leaves bits_per_raw_sample 0 for this codec");
    }
    if k == "level" && c == Some("vp9") && b == "-99" {
        return Some("FFmpeg reports no VP9 level");
    }
    if let Some(stream_key) = k.strip_prefix("frame.")
        && a == "-"
        && r.contains_key(stream_key)
    {
        return Some("FFmpeg copies the container's HDR metadata onto frames");
    }
    if k == "avg_frame_rate" && b == "25/1" && r.contains_key("_raw") {
        return Some("raw elementary stream: FFmpeg assumes 25 fps");
    }
    if k == "field_order" && (b == "unknown" || b == "N/A") && c == Some("hevc") {
        return Some("FFmpeg leaves raw HEVC field order unknown");
    }
    None
}

/// The first SPS NAL (escaped, header removed) of the record, else of the keyframe, as the wrapper walks it.
fn first_sps(t: &Track, codec: u32, nal_length_size: u8) -> Option<Vec<u8>> {
    let header = if codec == CODEC_HEVC { 2 } else { 1 };
    let is_sps = |n: &[u8]| {
        n.len() > header
            && if codec == CODEC_HEVC {
                (n[0] >> 1) & 0x3F == 33
            } else {
                n[0] & 0x1F == 7
            }
    };
    let mut units: Vec<Vec<u8>> = Vec::new();
    let d = &t.private;
    if codec == CODEC_H264 && d.len() > 7 && d[0] == 1 {
        let mut p = 6;
        for _ in 0..(d[5] & 0x1F) {
            let l = usize::from(u16::from_be_bytes([d[p], d[p + 1]]));
            units.push(d[p + 2..p + 2 + l].to_vec());
            p += 2 + l;
        }
    } else if codec == CODEC_HEVC && d.len() > 22 && (d[0] != 0 || d[1] != 0 || d[2] > 1) {
        let mut p = 23;
        for _ in 0..d[22] {
            let n = u16::from_be_bytes([d[p + 1], d[p + 2]]);
            p += 3;
            for _ in 0..n {
                let l = usize::from(u16::from_be_bytes([d[p], d[p + 1]]));
                units.push(d[p + 2..p + 2 + l].to_vec());
                p += 2 + l;
            }
        }
    }
    let frame = &t.first_frame;
    if nal_length_size > 0 {
        let n = usize::from(nal_length_size);
        let mut p = 0;
        while p + n <= frame.len() {
            let l = frame[p..p + n]
                .iter()
                .fold(0usize, |a, b| (a << 8) | usize::from(*b));
            p += n;
            if p + l > frame.len() {
                break;
            }
            units.push(frame[p..p + l].to_vec());
            p += l;
        }
    } else {
        let mut starts = Vec::new();
        for i in 0..frame.len().saturating_sub(2) {
            if frame[i..i + 3] == [0, 0, 1] {
                starts.push(i + 3);
            }
        }
        for (k, &s) in starts.iter().enumerate() {
            let mut e = starts.get(k + 1).map_or(frame.len(), |&x| x - 3);
            while e > s && frame[e - 1] == 0 {
                e -= 1;
            }
            units.push(frame[s..e].to_vec());
        }
    }
    units
        .into_iter()
        .find(|n| is_sps(n))
        .map(|n| n[header..].to_vec())
}

#[test]
#[ignore = "needs BALE_CODECPAR_AB_DIRS with test clips and ffprobe"]
fn codecpar_ab() {
    let dirs = std::env::var("BALE_CODECPAR_AB_DIRS").expect("BALE_CODECPAR_AB_DIRS");
    let dpb_tool = std::env::var("BALE_CODECPAR_AB_DPB").ok();
    let mut files: Vec<String> = Vec::new();
    for dir in dirs.split(':') {
        let mut list: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().path().to_string_lossy().into_owned())
            .filter(|p| !p.ends_with(".ts"))
            .collect();
        list.sort();
        files.extend(list);
    }
    let (mut total, mut bad, mut conventions, mut dpb_compared) = (0, 0, 0, 0);
    for path in &files {
        let name = path.rsplit('/').next().unwrap();
        println!("## {name}");
        let data = std::fs::read(path).unwrap();
        let reference = probe(path);
        let track = match container::open(&data, path) {
            Ok(t) => t,
            Err(e) => {
                println!("  CONTAINER ERROR: {e}");
                bad += 1;
                continue;
            }
        };
        let Some((codec, codec_name)) = codec_of(&track) else {
            println!("  CODEC NOT HANDLED: {}", track.codec);
            bad += 1;
            continue;
        };
        let c = container_video(&track, codec);
        let mut v = BaleVideoParams::default();
        // SAFETY: every pointer covers its slice; `track` outlives the call.
        let code = unsafe {
            bale_codecpar_video(
                &c,
                track.private.as_ptr(),
                track.private.len() as u64,
                track.first_frame.as_ptr(),
                track.first_frame.len() as u64,
                &mut v,
            )
        };
        let mine = ours(&track, codec_name, &v, code);
        if code != OK {
            println!("  CODECPAR ERROR: {code}");
            bad += 1;
            continue;
        }
        let keys: std::collections::BTreeSet<&String> = reference
            .keys()
            .filter(|k| *k != "_raw")
            .chain(mine.keys())
            .collect();
        for k in keys {
            let a = mine.get(k).map_or("-", String::as_str);
            let b = reference.get(k).map_or("-", String::as_str);
            total += 1;
            if same(k, a, b) {
                continue;
            }
            if let Some(why) = expected(k, a, b, &reference) {
                conventions += 1;
                println!("  expected {k}: ours={a} ffprobe={b} ({why})");
                continue;
            }
            bad += 1;
            println!("  DIFF {k}: ours={a} ffprobe={b}");
        }
        let sps = matches!(codec, CODEC_H264 | CODEC_HEVC)
            .then(|| first_sps(&track, codec, v.nal_length_size))
            .flatten();
        if matches!(codec, CODEC_H264 | CODEC_HEVC) && sps.is_none() {
            println!("  info no SPS for the DPB comparison");
        }
        if let (Some(tool), Some(sps)) = (&dpb_tool, sps) {
            let hex: String = sps.iter().map(|b| format!("{b:02x}")).collect();
            let kind = if codec == CODEC_HEVC { "hevc" } else { "h264" };
            let out = Command::new(tool)
                .args([kind, &hex])
                .output()
                .expect("dpb tool");
            let cpp = String::from_utf8_lossy(&out.stdout).trim().to_string();
            let ours = if v.valid & VP_DPB != 0 {
                v.dpb_size.to_string()
            } else {
                "0".into()
            };
            total += 1;
            dpb_compared += 1;
            println!("  info dpb ours={ours} cpp={cpp}");
            if cpp != ours {
                bad += 1;
                println!("  DIFF dpb_vs_wrapper_cpp: ours={ours} cpp={cpp}");
            }
        }
        if track.skipped_packets > 0 {
            println!("  info skipped_before_keyframe={}", track.skipped_packets);
        }
    }
    println!(
        "\n{} files, {total} field comparisons ({dpb_compared} DPB vs the wrapper's C++), {conventions} expected \
         FFmpeg-convention differences, {bad} unexplained differences",
        files.len()
    );
    assert_eq!(bad, 0, "unexplained differences");
}
