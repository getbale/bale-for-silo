//! Test-only (codecpar_ab), from the codec-parameters research prototype. Minimal container walkers:
//! just enough of Matroska/WebM and ISO BMFF to get the first video track's codec id, codec private /
//! sample-entry boxes, container colour and HDR metadata, and the first frame. Written from the Matroska
//! spec (RFC 9559) and ISO/IEC 14496-12/-15.

use std::collections::BTreeMap;

#[derive(Default, Debug)]
pub struct Track {
    #[allow(dead_code)]
    pub container: &'static str,
    pub codec: String,    // Matroska CodecID or the MP4 sample entry 4CC
    pub private: Vec<u8>, // CodecPrivate or avcC/hvcC/av1C/vpcC payload
    pub width: u32,
    pub height: u32,
    pub display: Option<(u32, u32)>, // MKV DisplayWidth/Height (unit 0) or MP4 pasp h/v spacing
    pub pasp: Option<(u32, u32)>,
    pub frame_rate: Option<(u64, u64)>,
    pub field_order: Option<u64>,     // MKV FieldOrder
    pub flag_interlaced: Option<u64>, // MKV FlagInterlaced
    /// H.273 code points from the container: primaries, transfer, matrix; range 0 unknown, 1 limited, 2 full.
    pub primaries: Option<u64>,
    pub transfer: Option<u64>,
    pub matrix: Option<u64>,
    pub range: Option<u64>,
    pub bits_per_channel: Option<u64>,
    pub chroma_siting: Option<(u64, u64)>,
    /// Mastering display: [Rx,Ry,Gx,Gy,Bx,By,Wx,Wy] as floats, then max/min luminance in cd/m2.
    pub mastering: Option<([f64; 8], f64, f64)>,
    pub cll: Option<(u64, u64)>,
    pub dovi: Option<Vec<u8>>,
    pub first_frame: Vec<u8>,
    /// Packets skipped before the first keyframe (a stream cut mid-GOP).
    pub skipped_packets: u32,
    /// Display matrix rotation in ffprobe's convention (degrees), MP4 tkhd only.
    pub rotation: Option<f64>,
    pub notes: Vec<String>,
}

// ---------------------------------------------------------------- Matroska

fn vint(data: &[u8], pos: usize, strip: bool) -> Option<(u64, usize)> {
    let first = *data.get(pos)?;
    if first == 0 {
        return None;
    }
    let len = first.leading_zeros() as usize + 1;
    if pos + len > data.len() {
        return None;
    }
    let mut value = if strip {
        (first & (0xFFu16 >> len) as u8) as u64
    } else {
        first as u64
    };
    for i in 1..len {
        value = (value << 8) | data[pos + i] as u64;
    }
    Some((value, len))
}

struct Element {
    id: u64,
    start: usize, // payload start
    end: usize,   // payload end
}

fn elements(data: &[u8], mut pos: usize, end: usize) -> Vec<Element> {
    let mut out = Vec::new();
    while pos < end {
        let Some((id, idlen)) = vint(data, pos, false) else {
            break;
        };
        let Some((size, slen)) = vint(data, pos + idlen, true) else {
            break;
        };
        let start = pos + idlen + slen;
        let unknown = size == (1u64 << (7 * slen)) - 1;
        let stop = if unknown {
            end
        } else {
            (start as u64 + size).min(end as u64) as usize
        };
        out.push(Element {
            id,
            start,
            end: stop,
        });
        if unknown {
            break; // unknown-size master: caller descends into it
        }
        pos = stop;
    }
    out
}

fn uint(data: &[u8], e: &Element) -> u64 {
    data[e.start..e.end]
        .iter()
        .fold(0u64, |a, b| (a << 8) | *b as u64)
}

fn float(data: &[u8], e: &Element) -> f64 {
    let b = &data[e.start..e.end];
    match b.len() {
        4 => f32::from_be_bytes(b.try_into().unwrap()) as f64,
        8 => f64::from_be_bytes(b.try_into().unwrap()),
        _ => 0.0,
    }
}

pub fn matroska(data: &[u8]) -> Result<Track, String> {
    let top = elements(data, 0, data.len());
    let segment = top
        .iter()
        .find(|e| e.id == 0x18538067)
        .ok_or("no Segment")?;
    let children = elements(data, segment.start, segment.end);
    let tracks = children
        .iter()
        .find(|e| e.id == 0x1654AE6B)
        .ok_or("no Tracks")?;
    let mut track = Track {
        container: "matroska",
        ..Default::default()
    };
    let mut number = 0;
    for entry in elements(data, tracks.start, tracks.end)
        .iter()
        .filter(|e| e.id == 0xAE)
    {
        let fields = elements(data, entry.start, entry.end);
        let ttype = fields.iter().find(|e| e.id == 0x83).map(|e| uint(data, e));
        if ttype != Some(1) {
            continue;
        }
        for f in &fields {
            match f.id {
                0xD7 => number = uint(data, f),
                0x86 => track.codec = String::from_utf8_lossy(&data[f.start..f.end]).into(),
                0x63A2 => track.private = data[f.start..f.end].to_vec(),
                0x23E383 => {
                    let ns = uint(data, f);
                    if ns > 0 {
                        track.frame_rate = Some((1_000_000_000, ns));
                    }
                }
                0xE0 => video_element(data, f, &mut track),
                0x41E4 => {
                    // BlockAdditionMapping: Dolby Vision configuration in BlockAddIDExtraData.
                    let mut kind = 0;
                    let mut extra = None;
                    for m in elements(data, f.start, f.end) {
                        match m.id {
                            0x41E7 => kind = uint(data, &m),
                            0x41ED => extra = Some(data[m.start..m.end].to_vec()),
                            _ => {}
                        }
                    }
                    let dvcc = u32::from_be_bytes(*b"dvcC") as u64;
                    let dvvc = u32::from_be_bytes(*b"dvvC") as u64;
                    if kind == dvcc || kind == dvvc {
                        track.dovi = extra;
                    }
                }
                _ => {}
            }
        }
        break;
    }
    if track.codec.is_empty() {
        return Err("no video track".into());
    }
    // First block of that track.
    'outer: for cluster in children.iter().filter(|e| e.id == 0x1F43B675) {
        for b in elements(data, cluster.start, cluster.end) {
            let block = match b.id {
                0xA3 => Some((b.start, b.end)),
                0xA0 => elements(data, b.start, b.end)
                    .iter()
                    .find(|e| e.id == 0xA1)
                    .map(|e| (e.start, e.end)),
                _ => None,
            };
            if let Some((s, e)) = block {
                let Some((tn, l)) = vint(data, s, true) else {
                    continue;
                };
                if tn != number {
                    continue;
                }
                let flags = data[s + l + 2];
                // SimpleBlock keyframe flag; a BlockGroup is a keyframe when it has no ReferenceBlock (0xFB).
                let key = if b.id == 0xA3 {
                    flags & 0x80 != 0
                } else {
                    !elements(data, b.start, b.end).iter().any(|e| e.id == 0xFB)
                };
                if !key {
                    track.skipped_packets += 1;
                    continue;
                }
                if flags & 0x06 != 0 {
                    track.notes.push("first block is laced".into());
                }
                track.first_frame = data[s + l + 3..e].to_vec();
                break 'outer;
            }
        }
    }
    Ok(track)
}

fn video_element(data: &[u8], video: &Element, track: &mut Track) {
    let (mut dw, mut dh, mut unit) = (None, None, 0);
    for v in elements(data, video.start, video.end) {
        match v.id {
            0xB0 => track.width = uint(data, &v) as u32,
            0xBA => track.height = uint(data, &v) as u32,
            0x54B0 => dw = Some(uint(data, &v) as u32),
            0x54BA => dh = Some(uint(data, &v) as u32),
            0x54B2 => unit = uint(data, &v),
            0x9A => track.flag_interlaced = Some(uint(data, &v)),
            0x9D => track.field_order = Some(uint(data, &v)),
            0x55B0 => {
                let mut siting = (0, 0);
                for c in elements(data, v.start, v.end) {
                    match c.id {
                        0x55B1 => track.matrix = Some(uint(data, &c)),
                        0x55B2 => track.bits_per_channel = Some(uint(data, &c)),
                        0x55B7 => siting.0 = uint(data, &c),
                        0x55B8 => siting.1 = uint(data, &c),
                        0x55B9 => track.range = Some(uint(data, &c)),
                        0x55BA => track.transfer = Some(uint(data, &c)),
                        0x55BB => track.primaries = Some(uint(data, &c)),
                        0x55BC => track.cll = Some((uint(data, &c), track.cll.map_or(0, |x| x.1))),
                        0x55BD => track.cll = Some((track.cll.map_or(0, |x| x.0), uint(data, &c))),
                        0x55D0 => {
                            let mut p = [0.0; 8];
                            let (mut max, mut min) = (0.0, 0.0);
                            for m in elements(data, c.start, c.end) {
                                match m.id {
                                    0x55D1..=0x55D8 => {
                                        p[(m.id - 0x55D1) as usize] = float(data, &m)
                                    }
                                    0x55D9 => max = float(data, &m),
                                    0x55DA => min = float(data, &m),
                                    _ => {}
                                }
                            }
                            track.mastering = Some((p, max, min));
                        }
                        _ => {}
                    }
                }
                if siting != (0, 0) {
                    track.chroma_siting = Some(siting);
                }
            }
            _ => {}
        }
    }
    if let (0, Some(w), Some(h)) = (unit, dw, dh) {
        track.display = Some((w, h));
    }
}

// ---------------------------------------------------------------- ISO BMFF

fn boxes(data: &[u8], mut pos: usize, end: usize) -> Vec<([u8; 4], usize, usize)> {
    let mut out = Vec::new();
    while pos + 8 <= end {
        let mut size = u32::from_be_bytes(data[pos..pos + 4].try_into().unwrap()) as u64;
        let kind: [u8; 4] = data[pos + 4..pos + 8].try_into().unwrap();
        let mut header = 8;
        if size == 1 && pos + 16 <= end {
            size = u64::from_be_bytes(data[pos + 8..pos + 16].try_into().unwrap());
            header = 16;
        } else if size == 0 {
            size = (end - pos) as u64;
        }
        if size < header as u64 || pos as u64 + size > end as u64 {
            break;
        }
        out.push((kind, pos + header, pos + size as usize));
        pos += size as usize;
    }
    out
}

fn find<'a>(
    list: &'a [([u8; 4], usize, usize)],
    kind: &[u8; 4],
) -> Option<&'a ([u8; 4], usize, usize)> {
    list.iter().find(|b| &b.0 == kind)
}

fn be32(d: &[u8], p: usize) -> u32 {
    u32::from_be_bytes(d[p..p + 4].try_into().unwrap())
}
fn be16(d: &[u8], p: usize) -> u16 {
    u16::from_be_bytes(d[p..p + 2].try_into().unwrap())
}

pub fn mp4(data: &[u8]) -> Result<Track, String> {
    let top = boxes(data, 0, data.len());
    let moov = find(&top, b"moov").ok_or("no moov")?;
    let mut track = Track {
        container: "mp4",
        ..Default::default()
    };
    for trak in boxes(data, moov.1, moov.2)
        .iter()
        .filter(|b| &b.0 == b"trak")
    {
        let tb = boxes(data, trak.1, trak.2);
        let Some(mdia) = find(&tb, b"mdia") else {
            continue;
        };
        if let Some(tkhd) = find(&tb, b"tkhd") {
            // Matrix {a b u, c d v, x y w}: a,b,c,d are 16.16 at offsets 40/44/52/56 (v0) or 52/56/64/68 (v1).
            let m = if data[tkhd.1] == 1 {
                tkhd.1 + 52
            } else {
                tkhd.1 + 40
            };
            let fx = |o: usize| be32(data, o) as i32 as f64 / 65536.0;
            let (a, b) = (fx(m), fx(m + 4));
            // ffprobe prints the counter-clockwise angle of the transform it would apply to display.
            let deg = b.atan2(a).to_degrees().round();
            if deg != 0.0 {
                track.rotation = Some(-deg);
            }
        }
        let mb = boxes(data, mdia.1, mdia.2);
        let Some(hdlr) = find(&mb, b"hdlr") else {
            continue;
        };
        if &data[hdlr.1 + 8..hdlr.1 + 12] != b"vide" {
            continue;
        }
        let mdhd = find(&mb, b"mdhd").ok_or("no mdhd")?;
        let timescale = if data[mdhd.1] == 1 {
            be32(data, mdhd.1 + 20)
        } else {
            be32(data, mdhd.1 + 12)
        };
        let minf = find(&mb, b"minf").ok_or("no minf")?;
        let stbl_list = boxes(data, minf.1, minf.2);
        let stbl = find(&stbl_list, b"stbl").ok_or("no stbl")?;
        let sb = boxes(data, stbl.1, stbl.2);
        let stsd = find(&sb, b"stsd").ok_or("no stsd")?;
        let entries = boxes(data, stsd.1 + 8, stsd.2);
        let entry = entries.first().ok_or("empty stsd")?;
        track.codec = String::from_utf8_lossy(&entry.0).into();
        track.width = be16(data, entry.1 + 24) as u32;
        track.height = be16(data, entry.1 + 26) as u32;
        for (kind, s, e) in boxes(data, entry.1 + 78, entry.2) {
            match &kind {
                b"avcC" | b"hvcC" | b"av1C" | b"vpcC" => track.private = data[s..e].to_vec(),
                b"dvcC" | b"dvvC" | b"dvwC" => track.dovi = Some(data[s..e].to_vec()),
                b"pasp" => track.pasp = Some((be32(data, s), be32(data, s + 4))),
                b"colr" if &data[s..s + 4] == b"nclx" => {
                    track.primaries = Some(be16(data, s + 4) as u64);
                    track.transfer = Some(be16(data, s + 6) as u64);
                    track.matrix = Some(be16(data, s + 8) as u64);
                    track.range = Some(if data[s + 10] & 0x80 != 0 { 2 } else { 1 });
                }
                b"colr" => track
                    .notes
                    .push(format!("colr {}", String::from_utf8_lossy(&data[s..s + 4]))),
                b"mdcv" => {
                    // ISO/IEC 23001-8 / ST 2086 order: G, B, R primaries, then white point; units 0.00002.
                    let c = |i: usize| be16(data, s + 2 * i) as f64 * 0.00002;
                    let p = [c(4), c(5), c(0), c(1), c(2), c(3), c(6), c(7)];
                    let max = be32(data, s + 16) as f64 * 0.0001;
                    let min = be32(data, s + 20) as f64 * 0.0001;
                    track.mastering = Some((p, max, min));
                }
                b"SmDm" => {
                    // VP codec ISO-BMFF binding, version/flags then R,G,B,W in 0.16 fixed point.
                    let c = |i: usize| be16(data, s + 4 + 2 * i) as f64 / 65536.0;
                    let p = [c(0), c(1), c(2), c(3), c(4), c(5), c(6), c(7)];
                    let max = be32(data, s + 20) as f64 / 256.0;
                    let min = be32(data, s + 24) as f64 / 16384.0;
                    track.mastering = Some((p, max, min));
                }
                b"clli" => track.cll = Some((be16(data, s) as u64, be16(data, s + 2) as u64)),
                b"CoLL" => track.cll = Some((be16(data, s + 4) as u64, be16(data, s + 6) as u64)),
                _ => {}
            }
        }
        // Average frame rate from stts.
        if let Some(stts) = find(&sb, b"stts") {
            let n = be32(data, stts.1 + 4) as usize;
            let (mut frames, mut duration) = (0u64, 0u64);
            for i in 0..n {
                let c = be32(data, stts.1 + 8 + 8 * i) as u64;
                let d = be32(data, stts.1 + 12 + 8 * i) as u64;
                frames += c;
                duration += c * d;
            }
            if duration > 0 {
                track.frame_rate = Some((frames * timescale as u64, duration));
            }
        }
        // First keyframe sample: stss (absent = every sample is a sync sample), then stsc/stco/stsz.
        let key_index = find(&sb, b"stss").map_or(1, |b| {
            if be32(data, b.1 + 4) > 0 {
                be32(data, b.1 + 8)
            } else {
                1
            }
        }) as usize;
        track.skipped_packets = key_index as u32 - 1;
        let offsets: Vec<u64> = if let Some(stco) = find(&sb, b"stco") {
            (0..be32(data, stco.1 + 4) as usize)
                .map(|i| be32(data, stco.1 + 8 + 4 * i) as u64)
                .collect()
        } else if let Some(co64) = find(&sb, b"co64") {
            (0..be32(data, co64.1 + 4) as usize)
                .map(|i| {
                    u64::from_be_bytes(
                        data[co64.1 + 8 + 8 * i..co64.1 + 16 + 8 * i]
                            .try_into()
                            .unwrap(),
                    )
                })
                .collect()
        } else {
            return Err("fragmented or no chunk offsets (not handled)".into());
        };
        let stsz = find(&sb, b"stsz").ok_or("no stsz")?;
        let fixed = be32(data, stsz.1 + 4) as usize;
        let size_of = |i: usize| {
            if fixed != 0 {
                fixed
            } else {
                be32(data, stsz.1 + 12 + 4 * i) as usize
            }
        };
        let stsc = find(&sb, b"stsc").ok_or("no stsc")?;
        let runs: Vec<(usize, usize)> = (0..be32(data, stsc.1 + 4) as usize)
            .map(|i| {
                (
                    be32(data, stsc.1 + 8 + 12 * i) as usize,
                    be32(data, stsc.1 + 12 + 12 * i) as usize,
                )
            })
            .collect();
        // Walk chunks until the sample (0-based) key_index - 1.
        let target = key_index - 1;
        let (mut sample, mut found) = (0usize, None);
        'chunks: for chunk in 1..=offsets.len() {
            let per = runs.iter().rev().find(|r| r.0 <= chunk).map_or(1, |r| r.1);
            let mut off = offsets[chunk - 1] as usize;
            for _ in 0..per {
                if sample == target {
                    found = Some((off, size_of(sample)));
                    break 'chunks;
                }
                off += size_of(sample);
                sample += 1;
            }
        }
        let (offset, size) = found.ok_or("keyframe sample not found")?;
        track.first_frame = data
            .get(offset..offset + size)
            .ok_or("sample out of range")?
            .to_vec();
        return Ok(track);
    }
    Err("no video track".into())
}

/// Raw Annex B elementary stream (.h264/.hevc): no codec configuration; the "first frame" is
/// everything up to and including the first keyframe's first slice NAL, so in-band SPS/PPS are in it.
pub fn annexb(data: &[u8], hevc: bool) -> Result<Track, String> {
    let mut track = Track {
        container: "annexb",
        ..Default::default()
    };
    track.codec = if hevc { "hev1".into() } else { "avc3".into() };
    let mut i = 0;
    let mut end = None;
    let mut slices_before = 0;
    while i + 4 <= data.len() {
        if data[i] == 0 && data[i + 1] == 0 && data[i + 2] == 1 {
            let h = data[i + 3];
            let (slice, key) = if hevc {
                let t = (h >> 1) & 0x3F;
                (t <= 31, (16..=23).contains(&t))
            } else {
                let t = h & 0x1F;
                (t == 1 || t == 5, t == 5)
            };
            if key {
                // Keep the whole NAL: up to the next start code.
                let mut j = i + 3;
                while j + 3 <= data.len() && !(data[j] == 0 && data[j + 1] == 0 && data[j + 2] == 1)
                {
                    j += 1;
                }
                end = Some(j.min(data.len()));
                break;
            } else if slice {
                slices_before += 1;
            }
            i += 3;
        } else {
            i += 1;
        }
    }
    let end = end.ok_or("no keyframe")?;
    track.skipped_packets = slices_before;
    track.first_frame = data[..end].to_vec();
    Ok(track)
}

pub fn open(data: &[u8], path: &str) -> Result<Track, String> {
    if path.ends_with(".h264") {
        annexb(data, false)
    } else if path.ends_with(".hevc") || path.ends_with(".h265") {
        annexb(data, true)
    } else if data.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) {
        matroska(data)
    } else if data.len() > 8 && (&data[4..8] == b"ftyp" || &data[4..8] == b"moov") {
        mp4(data)
    } else {
        Err("unsupported container".into())
    }
}

#[allow(dead_code)]
pub type Fields = BTreeMap<String, String>;
