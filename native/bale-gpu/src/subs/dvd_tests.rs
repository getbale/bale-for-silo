use super::*;

const TEST_PALETTE_TEXT: &str = "\
# VobSub index file, v7
size: 720x480
palette: 000000, ffffff, 202020, 808080, ff0000, 00ff00, 0000ff, ffff00, ff00ff, 00ffff, 804000, 408000, 004080, c0c0c0, e0e0e0, 101010
";

const TEST_NOPAL_TEXT: &str = "\
# VobSub index file, v7
size: 720x480
";

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

fn rle_line(row: &[u8]) -> Vec<u8> {
    let mut nibbles = Vec::new();
    let mut i = 0;
    while i < row.len() {
        let c = row[i] & 3;
        let mut j = i;
        while j < row.len() && row[j] == c && j - i < 255 {
            j += 1;
        }
        let run = j - i;
        let v = (run << 2) | usize::from(c);
        if run < 4 {
            nibbles.push((v & 0xf) as u8);
        } else if run < 16 {
            nibbles.push(((v >> 4) & 0xf) as u8);
            nibbles.push((v & 0xf) as u8);
        } else if run < 64 {
            nibbles.push(((v >> 8) & 0xf) as u8);
            nibbles.push(((v >> 4) & 0xf) as u8);
            nibbles.push((v & 0xf) as u8);
        } else {
            nibbles.push(0);
            nibbles.push(((v >> 8) & 0xf) as u8);
            nibbles.push(((v >> 4) & 0xf) as u8);
            nibbles.push((v & 0xf) as u8);
        }
        i = j;
    }
    if !nibbles.len().is_multiple_of(2) {
        nibbles.push(0);
    }
    nibbles
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&[hi, lo]| (hi << 4) | lo)
        .collect()
}

fn rle_field(rows: &[Vec<u8>], start: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let mut y = start;
    while y < rows.len() {
        out.extend_from_slice(&rle_line(&rows[y]));
        y += 2;
    }
    out
}

fn cmd_coords(x1: u16, y1: u16, w: u16, h: u16) -> [u8; 7] {
    let x2 = x1 + w - 1;
    let y2 = y1 + h - 1;
    [
        0x05,
        (x1 >> 4) as u8,
        (((x1 & 0xf) << 4) | (x2 >> 8)) as u8,
        (x2 & 0xff) as u8,
        (y1 >> 4) as u8,
        (((y1 & 0xf) << 4) | (y2 >> 8)) as u8,
        (y2 & 0xff) as u8,
    ]
}

fn build_spu(
    img: &[Vec<u8>],
    x: u16,
    y: u16,
    seqs: &[(u16, Vec<u8>)],
    colors: [u8; 4],
    alpha: [u8; 4],
    extra: &[u8],
) -> Vec<u8> {
    let h = img.len() as u16;
    let w = img[0].len() as u16;
    let top = rle_field(img, 0);
    let bot = rle_field(img, 1);
    let mut pix = Vec::with_capacity(top.len() + bot.len());
    pix.extend_from_slice(&top);
    pix.extend_from_slice(&bot);
    let off_top = 4u16;
    let off_bot = (4 + top.len()) as u16;

    let mut first = vec![
        0x03,
        (colors[3] << 4) | colors[2],
        (colors[1] << 4) | colors[0],
        0x04,
        (alpha[3] << 4) | alpha[2],
        (alpha[1] << 4) | alpha[0],
    ];
    first.extend_from_slice(&cmd_coords(x, y, w, h));
    first.push(0x06);
    first.extend_from_slice(&off_top.to_be_bytes());
    first.extend_from_slice(&off_bot.to_be_bytes());
    first.extend_from_slice(extra);
    first.extend_from_slice(&seqs[0].1);

    let mut blocks: Vec<(u16, Vec<u8>)> = Vec::with_capacity(seqs.len());
    blocks.push((seqs[0].0, first));
    for (d, body) in &seqs[1..] {
        blocks.push((*d, body.clone()));
    }

    let ctrl_start = 4 + pix.len();
    let mut offs = Vec::with_capacity(blocks.len());
    let mut pos = ctrl_start;
    for (_, body) in &blocks {
        offs.push(pos as u16);
        pos += 4 + body.len() + 1;
    }

    let mut ctrl = Vec::new();
    for (k, (d, body)) in blocks.iter().enumerate() {
        let nxt = if k + 1 < blocks.len() {
            offs[k + 1]
        } else {
            offs[k]
        };
        ctrl.extend_from_slice(&d.to_be_bytes());
        ctrl.extend_from_slice(&nxt.to_be_bytes());
        ctrl.extend_from_slice(body);
        ctrl.push(0xff);
    }

    let total = (4 + pix.len() + ctrl.len()) as u16;
    let mut out = Vec::with_capacity(usize::from(total));
    out.extend_from_slice(&total.to_be_bytes());
    out.extend_from_slice(&(ctrl_start as u16).to_be_bytes());
    out.extend_from_slice(&pix);
    out.extend_from_slice(&ctrl);
    out
}

/// Deterministic 256x32 pattern matching `mkspu.py`'s `img2`.
fn pattern_256x32() -> Vec<Vec<u8>> {
    (0..32)
        .map(|y| (0..256).map(|x| ((x / 8 + y / 4) % 4) as u8).collect())
        .collect()
}

/// Simple 20x12 box with a 2-pixel transparent border (index 0) and solid interior (index 1/2).
fn bordered_box() -> Vec<Vec<u8>> {
    let mut img = vec![vec![0u8; 20]; 12];
    for row in &mut img[2..10] {
        for cell in &mut row[3..17] {
            *cell = 1;
        }
        row[3] = 2;
        row[16] = 2;
    }
    img
}

fn empty_event() -> BaleSubDvdEvent {
    BaleSubDvdEvent {
        start_ms: 0,
        end_ms: 0,
        canvas_w: 0,
        canvas_h: 0,
        rects: core::ptr::null(),
        count: 0,
        forced: 0,
        reserved: [0; 2],
    }
}

#[test]
fn synthetic_cases_match_ffmpeg_reference() {
    let cfg = parse_codec_private(TEST_PALETTE_TEXT.as_bytes(), 0, 0);
    assert_eq!((cfg.canvas_w, cfg.canvas_h), (720, 480));
    assert!(cfg.palette.is_some());

    // 1. Partial alpha across all 4 indices (mkspu.py #13, FFmpeg ref syn480_copy #13).
    let pkt = build_spu(
        &pattern_256x32(),
        50,
        50,
        &[(0, vec![0x01]), (300, vec![0x02])],
        [1, 2, 3, 4],
        [2, 7, 11, 15],
        &[],
    );
    let ev = decode(&cfg, &pkt).unwrap().unwrap();
    assert_eq!((ev.start_ms, ev.end_ms), (0, 3413));
    assert_eq!(ev.rects.len(), 1);
    let r = &ev.rects[0];
    assert_eq!((r.x, r.y, r.w, r.h, r.forced), (50, 50, 256, 32, false));
    assert_eq!(
        r.palette,
        [0x22ff_ffff, 0x7720_2020, 0xbb80_8080, 0xffff_0000]
    );
    assert_eq!(fnv1a(&r.indices), 0x37e4_938a_c027_d325);

    // 2. Forced subtitle (0x00) is NOT cropped; normal (0x01) IS cropped.
    let box_img = bordered_box();
    let forced_pkt = build_spu(
        &box_img,
        230,
        420,
        &[(0, vec![0x00]), (150, vec![0x02])],
        [0, 1, 2, 3],
        [0, 15, 15, 15],
        &[],
    );
    let ev = decode(&cfg, &forced_pkt).unwrap().unwrap();
    assert_eq!((ev.start_ms, ev.end_ms), (0, 1706));
    assert_eq!(
        (
            ev.rects[0].x,
            ev.rects[0].y,
            ev.rects[0].w,
            ev.rects[0].h,
            ev.rects[0].forced
        ),
        (230, 420, 20, 12, true)
    );

    let normal_pkt = build_spu(
        &box_img,
        230,
        420,
        &[(0, vec![0x01]), (150, vec![0x02])],
        [0, 1, 2, 3],
        [0, 15, 15, 15],
        &[],
    );
    let ev = decode(&cfg, &normal_pkt).unwrap().unwrap();
    assert_eq!(
        (
            ev.rects[0].x,
            ev.rects[0].y,
            ev.rects[0].w,
            ev.rects[0].h,
            ev.rects[0].forced
        ),
        (233, 422, 14, 8, false)
    );

    // 3. Delayed start in a second sequence (20 ticks -> 227 ms, 150 ticks -> 1706 ms).
    let delayed_pkt = build_spu(
        &box_img,
        230,
        420,
        &[(0, vec![]), (20, vec![0x01]), (150, vec![0x02])],
        [0, 1, 2, 3],
        [0, 15, 15, 15],
        &[],
    );
    let ev = decode(&cfg, &delayed_pkt).unwrap().unwrap();
    assert_eq!((ev.start_ms, ev.end_ms), (227, 1706));

    // 4. Faded: contrast changes in later sequences are ignored (state at display start).
    let fade_pkt = build_spu(
        &box_img,
        200,
        400,
        &[
            (0, vec![0x01, 0x04, 0x33, 0x30]),
            (5, vec![0x04, 0x66, 0x60]),
            (10, vec![0x04, 0x99, 0x90]),
            (15, vec![0x04, 0xcc, 0xc0]),
            (20, vec![0x04, 0xff, 0xf0]),
            (200, vec![0x02]),
        ],
        [0, 1, 2, 3],
        [0, 3, 3, 3],
        &[],
    );
    let ev = decode(&cfg, &fade_pkt).unwrap().unwrap();
    assert_eq!((ev.start_ms, ev.end_ms), (0, 2275));
    assert_eq!(
        ev.rects[0].palette,
        [0x0000_0000, 0x33ff_ffff, 0x3320_2020, 0x3380_8080]
    );

    // 5. Recoloured in a later sequence: ignored, keeps colours at display start.
    let recolor_pkt = build_spu(
        &box_img,
        200,
        400,
        &[
            (0, vec![0x01]),
            (60, vec![0x03, 0x8e, 0x52]),
            (150, vec![0x02]),
        ],
        [0, 5, 6, 7],
        [0, 15, 15, 15],
        &[],
    );
    let ev = decode(&cfg, &recolor_pkt).unwrap().unwrap();
    assert_eq!((ev.start_ms, ev.end_ms), (0, 1706));
    assert_eq!(
        ev.rects[0].palette,
        [0x0000_0000, 0xff00_ff00, 0xff00_00ff, 0xffff_ff00]
    );

    // 6. CHG_COLCON (0x07) is skipped cleanly by its length field.
    let mut cc = vec![0x07, 0x00, 16];
    cc.extend_from_slice(&[
        0x01, 0x68, 0x11, 0x97, 0x01, 0x90, 0x23, 0x45, 0x6f, 0xff, 0x0f, 0xff, 0xff, 0xff,
    ]);
    let cc_pkt = build_spu(
        &box_img,
        160,
        360,
        &[(0, vec![0x01]), (200, vec![0x02])],
        [0, 1, 2, 3],
        [0, 15, 15, 15],
        &cc,
    );
    let ev = decode(&cfg, &cc_pkt).unwrap().unwrap();
    assert_eq!((ev.start_ms, ev.end_ms), (0, 2275));

    // 7. All-transparent (alpha all 0) -> None.
    let transp_pkt = build_spu(
        &box_img,
        50,
        50,
        &[(0, vec![0x01]), (100, vec![0x02])],
        [0, 1, 2, 3],
        [0, 0, 0, 0],
        &[],
    );
    assert_eq!(decode(&cfg, &transp_pkt).unwrap(), None);

    // 8. Clear-only (stop, no start) -> None.
    let clear_pkt = build_spu(
        &[vec![0, 0], vec![0, 0]],
        0,
        0,
        &[(0, vec![0x02])],
        [0, 1, 2, 3],
        [0, 15, 15, 15],
        &[],
    );
    assert_eq!(decode(&cfg, &clear_pkt).unwrap(), None);

    // 9. Open-ended (no stop) -> end_ms == 0.
    let open_pkt = build_spu(
        &box_img,
        100,
        300,
        &[(0, vec![0x01])],
        [0, 1, 2, 3],
        [0, 15, 15, 15],
        &[],
    );
    let ev = decode(&cfg, &open_pkt).unwrap().unwrap();
    assert_eq!((ev.start_ms, ev.end_ms), (0, 0));

    // 10. Edge-of-canvas rect (bottom-right of 720x480).
    let edge_pkt = build_spu(
        &box_img,
        720 - 20,
        480 - 12,
        &[(0, vec![0x01]), (100, vec![0x02])],
        [0, 1, 2, 3],
        [0, 15, 15, 15],
        &[],
    );
    let ev = decode(&cfg, &edge_pkt).unwrap().unwrap();
    assert_eq!((ev.start_ms, ev.end_ms), (0, 1137));
    assert_eq!(
        (ev.rects[0].x, ev.rects[0].y, ev.rects[0].w, ev.rects[0].h),
        (703, 470, 14, 8)
    );

    // 11. Last stop wins (stop at 0, 50, 90 -> 90 ticks = 1024 ms).
    let multi_stop_pkt = build_spu(
        &box_img,
        100,
        100,
        &[(0, vec![0x02, 0x01]), (50, vec![0x02]), (90, vec![0x02])],
        [0, 1, 2, 3],
        [0, 15, 15, 15],
        &[],
    );
    let ev = decode(&cfg, &multi_stop_pkt).unwrap().unwrap();
    assert_eq!((ev.start_ms, ev.end_ms), (0, 1024));
}

#[test]
fn palette_guess_without_palette_line_matches_ffmpeg() {
    let cfg = parse_codec_private(TEST_NOPAL_TEXT.as_bytes(), 0, 0);
    assert!(cfg.palette.is_none());
    let img = pattern_256x32();

    // FFmpeg ref syn480nopal_copy #13, #17, #18, #19, #20:
    let cases: &[([u8; 4], [u8; 4], [u32; 4])] = &[
        (
            [1, 2, 3, 4],
            [2, 7, 11, 15],
            [0x2200_0000, 0x7754_5454, 0xbba9_a9a9, 0xfffe_fefe],
        ),
        (
            [3, 0, 2, 1],
            [0, 15, 15, 15],
            [0x0000_0000, 0xff00_0000, 0xff7f_7f7f, 0xfffe_fefe],
        ),
        (
            [1, 1, 2, 2],
            [0, 15, 15, 15],
            [0x0000_0000, 0xff00_0000, 0xfffe_fefe, 0xfffe_fefe],
        ),
        (
            [0, 7, 7, 7],
            [0, 0, 15, 0],
            [0x0000_0000, 0x0000_0000, 0xfffe_fefe, 0x0000_0000],
        ),
        (
            [9, 4, 12, 4],
            [15, 8, 15, 4],
            [0xff00_0000, 0x887f_7f7f, 0xfffe_fefe, 0x447f_7f7f],
        ),
    ];

    for &(colors, alpha, expected_pal) in cases {
        let pkt = build_spu(
            &img,
            60,
            60,
            &[(0, vec![0x01]), (100, vec![0x02])],
            colors,
            alpha,
            &[],
        );
        let ev = decode(&cfg, &pkt).unwrap().unwrap();
        assert_eq!(ev.rects[0].palette, expected_pal);
        assert_eq!(fnv1a(&ev.rects[0].indices), 0x37e4_938a_c027_d325);
    }
}

#[test]
fn split_packets_and_reset_mid_spu() {
    let cfg = parse_codec_private(TEST_PALETTE_TEXT.as_bytes(), 0, 0);
    let pkt = build_spu(
        &pattern_256x32(),
        50,
        50,
        &[(0, vec![0x01]), (300, vec![0x02])],
        [1, 2, 3, 4],
        [2, 7, 11, 15],
        &[],
    );
    let mid = pkt.len() / 2;

    // Split across two calls: first returns None, second returns the event.
    let mut dec = Decoder::default();
    assert_eq!(dec.decode(&cfg, &pkt[..mid]).unwrap(), None);
    let ev = dec.decode(&cfg, &pkt[mid..]).unwrap().unwrap();
    assert_eq!(fnv1a(&ev.rects[0].indices), 0x37e4_938a_c027_d325);

    // Reset mid-SPU drops the first half, so a fresh whole packet decodes cleanly.
    assert_eq!(dec.decode(&cfg, &pkt[..mid]).unwrap(), None);
    dec.reset();
    let ev = dec.decode(&cfg, &pkt).unwrap().unwrap();
    assert_eq!(fnv1a(&ev.rects[0].indices), 0x37e4_938a_c027_d325);
}

#[test]
fn caps_reject_oversized_spu_area_and_sequences() {
    let cfg = parse_codec_private(TEST_PALETTE_TEXT.as_bytes(), 0, 0);

    // 1. Over-64-KiB SPU -> Error::TooLarge.
    let big = vec![0u8; MAX_PACKET + 1];
    assert_eq!(decode(&cfg, &big), Err(Error::TooLarge));

    // 2. Over-1920x1080 area (1921x2) -> Error::TooLarge.
    let mut area_spu = vec![0u8; 4]; // header placeholder
    area_spu.extend_from_slice(&[0x00, 0x00]); // minimal RLE placeholders
    let ctrl_start = area_spu.len() as u16;
    area_spu.extend_from_slice(&0u16.to_be_bytes()); // date
    area_spu.extend_from_slice(&ctrl_start.to_be_bytes()); // next = self
    area_spu.extend_from_slice(&[0x03, 0x32, 0x10, 0x04, 0xff, 0xf0]);
    area_spu.extend_from_slice(&cmd_coords(0, 0, (MAX_W + 1) as u16, 2));
    area_spu.extend_from_slice(&[0x06, 0x00, 0x04, 0x00, 0x05, 0x01, 0xff]);
    let total = area_spu.len() as u16;
    area_spu[0..2].copy_from_slice(&total.to_be_bytes());
    area_spu[2..4].copy_from_slice(&ctrl_start.to_be_bytes());
    assert_eq!(decode(&cfg, &area_spu), Err(Error::TooLarge));

    // 3. >64 control sequences: only the first 64 are read, later ones are ignored (no error).
    // A stop command in the 64th sequence counts; one in the 65th does not.
    let chain = |stop_at: u16| -> Vec<u8> {
        let seqs: Vec<(u16, Vec<u8>)> = (0..=MAX_SEQUENCES as u16)
            .map(|i| match i {
                0 => (0, vec![0x01]),
                i if i == stop_at => (i, vec![0x02]),
                i => (i, vec![]),
            })
            .collect();
        build_spu(
            &[vec![1, 1], vec![1, 1]],
            0,
            0,
            &seqs,
            [0, 1, 2, 3],
            [0, 15, 15, 15],
            &[],
        )
    };
    let last_read = MAX_SEQUENCES as u16 - 1;
    let ev = decode(&cfg, &chain(last_read))
        .expect("64 sequences decode")
        .expect("event");
    assert_eq!(ev.end_ms, (u32::from(last_read) << 10) / 90);
    let ev = decode(&cfg, &chain(last_read + 1))
        .expect("65 sequences decode")
        .expect("event");
    assert_eq!(ev.end_ms, 0);
}

#[test]
fn c_abi_smoke_and_null_checks() {
    assert_eq!(bale_sub_dvd_abi_version(), 1);
    let mut ev = empty_event();

    // SAFETY: exercising null-pointer guards defined by the C ABI.
    unsafe {
        assert!(bale_sub_dvd_create(core::ptr::null(), 10, 720, 480).is_null());
        assert_eq!(
            bale_sub_dvd_decode(core::ptr::null_mut(), core::ptr::null(), 0, &mut ev),
            E_ARG
        );
        bale_sub_dvd_reset(core::ptr::null_mut());
        bale_sub_dvd_destroy(core::ptr::null_mut());

        let h = bale_sub_dvd_create(TEST_PALETTE_TEXT.as_ptr(), TEST_PALETTE_TEXT.len(), 0, 0);
        assert!(!h.is_null());
        assert_eq!(bale_sub_dvd_decode(h, core::ptr::null(), 4, &mut ev), E_ARG);
        assert_eq!(
            bale_sub_dvd_decode(h, [0u8; 4].as_ptr(), 4, core::ptr::null_mut()),
            E_ARG
        );

        let pkt = build_spu(
            &pattern_256x32(),
            50,
            50,
            &[(0, vec![0x01]), (300, vec![0x02])],
            [1, 2, 3, 4],
            [2, 7, 11, 15],
            &[],
        );
        let rc = bale_sub_dvd_decode(h, pkt.as_ptr(), pkt.len(), &mut ev);
        assert_eq!(rc, EVENT);
        assert_eq!((ev.start_ms, ev.end_ms), (0, 3413));
        assert_eq!((ev.canvas_w, ev.canvas_h), (720, 480));
        assert_eq!(ev.count, 1);
        assert_eq!(ev.forced, 0);
        assert_eq!(ev.reserved, [0, 0]);
        assert!(!ev.rects.is_null());
        let rect = &*ev.rects;
        assert_eq!(
            (
                rect.x,
                rect.y,
                rect.w,
                rect.h,
                rect.linesize,
                rect.nb_colors
            ),
            (50, 50, 256, 32, 256, 4)
        );
        let indices = core::slice::from_raw_parts(rect.indices, (rect.w * rect.h) as usize);
        let palette = core::slice::from_raw_parts(rect.palette, 4);
        assert_eq!(fnv1a(indices), 0x37e4_938a_c027_d325);
        assert_eq!(
            palette,
            &[0x22ff_ffff, 0x7720_2020, 0xbb80_8080, 0xffff_0000]
        );

        bale_sub_dvd_reset(h);
        bale_sub_dvd_destroy(h);
    }
}

#[test]
fn deterministic_mutation_fuzz_never_panics() {
    let seed_pkts = [
        build_spu(
            &pattern_256x32(),
            50,
            50,
            &[(0, vec![0x01]), (300, vec![0x02])],
            [1, 2, 3, 4],
            [2, 7, 11, 15],
            &[],
        ),
        build_spu(
            &bordered_box(),
            230,
            420,
            &[(0, vec![0x00]), (150, vec![0x02])],
            [0, 1, 2, 3],
            [0, 15, 15, 15],
            &[],
        ),
    ];
    let mut state = 0x5eed_cafe_1234_5678u64;
    let mut next_u64 = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };

    let mut dec = Decoder::default();
    let mut cfg = parse_codec_private(TEST_PALETTE_TEXT.as_bytes(), 720, 480);
    for iter in 0..4000usize {
        if iter.is_multiple_of(500) {
            dec.reset();
        }
        if iter.is_multiple_of(4) {
            let mut cp = TEST_PALETTE_TEXT.as_bytes().to_vec();
            let pos = (next_u64() as usize) % cp.len();
            cp[pos] ^= (next_u64() as u8) | 1;
            cfg = parse_codec_private(&cp, 720, 480);
        }
        let mut pkt = seed_pkts[(next_u64() as usize) % seed_pkts.len()].clone();
        let mutations = 1 + ((next_u64() as usize) % 5);
        for _ in 0..mutations {
            match next_u64() % 5 {
                0 if !pkt.is_empty() => {
                    let i = (next_u64() as usize) % pkt.len();
                    pkt[i] ^= 1u8 << (next_u64() % 8);
                }
                1 if !pkt.is_empty() => {
                    let i = (next_u64() as usize) % pkt.len();
                    pkt[i] = next_u64() as u8;
                }
                2 if pkt.len() > 2 => {
                    let new_len = (next_u64() as usize) % pkt.len();
                    pkt.truncate(new_len);
                }
                3 if pkt.len() >= 4 => {
                    let i = (next_u64() as usize) % (pkt.len() - 1);
                    let v = if next_u64().is_multiple_of(2) {
                        0xffffu16
                    } else {
                        next_u64() as u16
                    };
                    pkt[i..i + 2].copy_from_slice(&v.to_be_bytes());
                }
                _ => {
                    pkt.push(next_u64() as u8);
                }
            }
        }
        if let Ok(Some(ev)) = dec.decode(&cfg, &pkt) {
            for r in &ev.rects {
                assert!(r.w as usize <= MAX_W && r.h as usize <= MAX_H);
                assert_eq!(r.indices.len(), r.w as usize * r.h as usize);
                assert!(r.indices.iter().all(|&b| b < 4));
            }
        }
    }
}

/// Optional test against FFmpeg's FATE `sub/vobsub.idx` + `vobsub.sub` (or `real.idx`/`real.sub`).
/// Skipped when `BALE_TEST_VOBSUB_DIR` is unset.
#[test]
fn fate_vobsub_sample_from_env() {
    let Ok(dir) = std::env::var("BALE_TEST_VOBSUB_DIR") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    let (idx_path, sub_path) = if dir.join("vobsub.idx").exists() {
        (dir.join("vobsub.idx"), dir.join("vobsub.sub"))
    } else {
        (dir.join("real.idx"), dir.join("real.sub"))
    };
    let idx = std::fs::read(&idx_path).expect("read .idx");
    let sub = std::fs::read(&sub_path).expect("read .sub");
    let cfg = parse_codec_private(&idx, 720, 480);

    let mut dec = Decoder::default();
    let mut events = 0usize;
    let mut pos = 0usize;
    while pos + 2048 <= sub.len() {
        let pack = &sub[pos..pos + 2048];
        pos += 2048;
        // MPEG-PS pack header (14 bytes + stuffing) followed by private stream 1 (0x000001bd).
        if pack.get(0..4) != Some(&[0x00, 0x00, 0x01, 0xba]) {
            continue;
        }
        let stuff = usize::from(pack[13] & 0x07);
        let pes = 14 + stuff;
        if pack.get(pes..pes + 4) != Some(&[0x00, 0x00, 0x01, 0xbd]) {
            continue;
        }
        let pes_len = usize::from(u16::from_be_bytes([pack[pes + 4], pack[pes + 5]]));
        let hdr_len = usize::from(pack[pes + 8]);
        let payload_start = pes + 9 + hdr_len;
        let payload_end = (pes + 6 + pes_len).min(pack.len());
        if payload_start >= payload_end || pack[payload_start] != 0x20 {
            continue;
        }
        let spu_chunk = &pack[payload_start + 1..payload_end];
        if let Some(ev) = dec.decode(&cfg, spu_chunk).expect("decode FATE SPU") {
            assert_eq!(ev.rects.len(), 1);
            let r = &ev.rects[0];
            assert!(r.w > 0 && r.h > 0 && r.w as usize <= MAX_W && r.h as usize <= MAX_H);
            assert_eq!(r.indices.len(), r.w as usize * r.h as usize);
            events += 1;
        }
    }
    assert!(
        events >= 40,
        "expected >= 40 decoded FATE events, got {events}"
    );
}
