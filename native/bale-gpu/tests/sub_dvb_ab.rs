//! Opt-in A/B against FFmpeg's `dvbsub` decoder through the C exports:
//! `BALE_SUB_DVB_AB_DIR=<dir> cargo nextest run --run-ignored all sub_dvb_ab`, where `<dir>` holds
//! one `<fixture>.jsonl` per fixture: a header line, then per packet `packet` (hex), `got`, `start`,
//! `end`, `canvas` [w, h] and `rects` (x, y, w, h, linesize, nb_colors, palette, indices hex), as
//! FFmpeg reported them. Files whose name starts with `opt_` (option probes) are skipped. Every
//! packet must match field by field, except the known deliberate differences listed below, which
//! must differ (the decoder follows the standard there).
use bale_gpu::subs::bitmap::BaleSubBitmapRect;
use bale_gpu::subs::dvb::*;
use std::collections::BTreeMap;

#[derive(Debug, Clone)]
enum J {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<J>),
    Obj(BTreeMap<String, J>),
}

impl J {
    fn get(&self, key: &str) -> &J {
        match self {
            J::Obj(m) => m.get(key).unwrap_or(&J::Null),
            _ => &J::Null,
        }
    }
    fn int(&self) -> i64 {
        match self {
            J::Num(n) => *n as i64,
            J::Bool(b) => i64::from(*b),
            _ => panic!("not a number: {self:?}"),
        }
    }
    fn str(&self) -> &str {
        match self {
            J::Str(s) => s,
            _ => panic!("not a string: {self:?}"),
        }
    }
    fn arr(&self) -> &[J] {
        match self {
            J::Arr(a) => a,
            _ => panic!("not an array: {self:?}"),
        }
    }
}

fn parse(s: &[u8], i: &mut usize) -> J {
    while s[*i].is_ascii_whitespace() {
        *i += 1;
    }
    match s[*i] {
        b'{' => {
            *i += 1;
            let mut m = BTreeMap::new();
            loop {
                while s[*i].is_ascii_whitespace() || s[*i] == b',' {
                    *i += 1;
                }
                if s[*i] == b'}' {
                    *i += 1;
                    return J::Obj(m);
                }
                let J::Str(k) = parse(s, i) else {
                    panic!("key")
                };
                while s[*i] != b':' {
                    *i += 1;
                }
                *i += 1;
                m.insert(k, parse(s, i));
            }
        }
        b'[' => {
            *i += 1;
            let mut a = Vec::new();
            loop {
                while s[*i].is_ascii_whitespace() || s[*i] == b',' {
                    *i += 1;
                }
                if s[*i] == b']' {
                    *i += 1;
                    return J::Arr(a);
                }
                a.push(parse(s, i));
            }
        }
        b'"' => {
            *i += 1;
            let start = *i;
            while s[*i] != b'"' {
                assert_ne!(s[*i], b'\\', "escapes not expected");
                *i += 1;
            }
            *i += 1;
            J::Str(String::from_utf8(s[start..*i - 1].to_vec()).unwrap())
        }
        b't' => {
            *i += 4;
            J::Bool(true)
        }
        b'f' => {
            *i += 5;
            J::Bool(false)
        }
        b'n' => {
            *i += 4;
            J::Null
        }
        _ => {
            let start = *i;
            while *i < s.len() && matches!(s[*i], b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9') {
                *i += 1;
            }
            J::Num(std::str::from_utf8(&s[start..*i]).unwrap().parse().unwrap())
        }
    }
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

/// FFmpeg departures from EN 300 743 that the decoder deliberately does not copy (fixture, packet):
/// A = no CLUT segment (FFmpeg's compute_clut invents a palette), B = last reduced CLUT entry
/// (FFmpeg drops it), C = non-modifying colour (FFmpeg packs the line left), D = canvas 0x0 before
/// a page composition (FFmpeg).
const KNOWN: &[(&str, usize, char)] = &[
    ("defclut_ts", 0, 'A'),
    ("defclut_ts", 1, 'A'),
    ("defclut_ts", 2, 'A'),
    ("defclut_ts", 3, 'B'),
    ("defclut_copy_mkv", 0, 'A'),
    ("defclut_copy_mkv", 1, 'A'),
    ("defclut_copy_mkv", 2, 'A'),
    ("defclut_copy_mkv", 3, 'B'),
    ("probe_ts", 1, 'A'),
    ("probe_ts", 6, 'B'),
    ("probe_copy_mkv", 1, 'A'),
    ("probe_copy_mkv", 6, 'B'),
    ("nonmod_ts", 0, 'C'),
    ("nonmod_copy_mkv", 0, 'C'),
    ("split_ts", 1, 'D'),
    ("split_copy_mkv", 1, 'D'),
];

fn compare(ev: Option<&BaleSubDvbEvent>, p: &J) -> Vec<String> {
    let mut diffs = Vec::new();
    let got = p.get("got").int() == 1;
    let Some(e) = ev else {
        if got {
            diffs.push("ffmpeg emits, bale does not".into());
        }
        return diffs;
    };
    if !got {
        return vec!["bale emits, ffmpeg does not".into()];
    }
    if i64::from(e.start_ms) != p.get("start").int() {
        diffs.push(format!("start {}", e.start_ms));
    }
    if i64::from(e.end_ms) != p.get("end").int() {
        diffs.push(format!("end {}", e.end_ms));
    }
    let rr = p.get("rects").arr();
    let fc = p.get("canvas").arr();
    if !rr.is_empty()
        && (i64::from(e.canvas_w), i64::from(e.canvas_h)) != (fc[0].int(), fc[1].int())
    {
        diffs.push(format!("canvas {}x{}", e.canvas_w, e.canvas_h));
    }
    if rr.len() != e.count as usize {
        diffs.push(format!("rect count {} vs {}", e.count, rr.len()));
        return diffs;
    }
    let rects: &[BaleSubBitmapRect] = if e.count == 0 {
        assert!(e.rects.is_null());
        &[]
    } else {
        // SAFETY: the handle owns `count` rects until the next call.
        unsafe { std::slice::from_raw_parts(e.rects, e.count as usize) }
    };
    for (k, (r, f)) in rects.iter().zip(rr).enumerate() {
        let geo = [r.x, r.y, r.w, r.h, r.linesize, r.nb_colors].map(i64::from);
        let fgeo = ["x", "y", "w", "h", "linesize", "nb_colors"].map(|k| f.get(k).int());
        if geo != fgeo {
            diffs.push(format!("rect {k} geometry {geo:?} vs {fgeo:?}"));
            continue;
        }
        // SAFETY: nb_colors palette entries and h * linesize indices, owned by the handle.
        let (pal, idx) = unsafe {
            (
                std::slice::from_raw_parts(r.palette, r.nb_colors as usize),
                std::slice::from_raw_parts(r.indices, (r.h * r.linesize) as usize),
            )
        };
        let fp: Vec<u32> = f
            .get("palette")
            .arr()
            .iter()
            .map(|v| v.int() as u32)
            .collect();
        if fp != pal {
            diffs.push(format!("rect {k} palette"));
        }
        if unhex(f.get("indices").str()) != idx {
            diffs.push(format!("rect {k} indices"));
        }
    }
    diffs
}

#[test]
#[ignore = "needs BALE_SUB_DVB_AB_DIR with FFmpeg reference dumps"]
fn sub_dvb_ab() {
    let root = std::env::var("BALE_SUB_DVB_AB_DIR").expect("BALE_SUB_DVB_AB_DIR");
    let mut files: Vec<_> = std::fs::read_dir(&root)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "jsonl"))
        .filter(|p| !p.file_name().unwrap().to_string_lossy().starts_with("opt_"))
        .collect();
    files.sort();
    let (mut same, mut known, mut events, mut rects) = (0, 0, 0, 0);
    let mut unexpected = Vec::new();
    for path in &files {
        let stem = path.file_stem().unwrap().to_string_lossy().into_owned();
        let text = std::fs::read_to_string(path).unwrap();
        let mut lines = text.lines().filter(|l| !l.trim().is_empty());
        let header = parse(lines.next().unwrap().as_bytes(), &mut 0);
        let extradata = unhex(header.get("extradata").str());
        // SAFETY: valid pointers for the given sizes; one handle per fixture.
        let h = unsafe { bale_sub_dvb_create(extradata.as_ptr(), extradata.len()) };
        assert!(!h.is_null());
        for (i, line) in lines.enumerate() {
            let p = parse(line.as_bytes(), &mut 0);
            let pkt = unhex(p.get("packet").str());
            let mut ev = BaleSubDvbEvent {
                start_ms: 0,
                end_ms: 0,
                canvas_w: 0,
                canvas_h: 0,
                rects: std::ptr::null(),
                count: 0,
                reserved: [0; 3],
            };
            // SAFETY: as above.
            let ret = unsafe { bale_sub_dvb_decode(h, pkt.as_ptr(), pkt.len(), &mut ev) };
            if ret == EVENT {
                events += 1;
                rects += ev.count;
            }
            let diffs = compare((ret == EVENT).then_some(&ev), &p);
            let is_known = KNOWN.iter().any(|&(f, k, _)| f == stem && k == i);
            match (diffs.is_empty(), is_known) {
                (true, false) => same += 1,
                (false, true) => known += 1,
                (true, true) => unexpected.push(format!(
                    "{stem} packet {i}: expected a known difference, got identical"
                )),
                (false, false) => {
                    unexpected.push(format!("{stem} packet {i}: {}", diffs.join("; ")))
                }
            }
        }
        // SAFETY: handle from create, not used again.
        unsafe { bale_sub_dvb_destroy(h) };
    }
    println!(
        "sub_dvb_ab: {} files, {same} identical, {known} known differences, {} unexpected ({events} events, {rects} rects)",
        files.len(),
        unexpected.len()
    );
    assert!(unexpected.is_empty(), "{}", unexpected.join("\n"));
    assert_eq!(known, KNOWN.len());
}
