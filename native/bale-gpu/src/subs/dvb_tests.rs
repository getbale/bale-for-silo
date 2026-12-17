use super::*;

// ------------------------------------------------------------------ packet builders (EN 300 743 §7.2)

fn seg(ty: u8, body: &[u8]) -> Vec<u8> {
    let mut v = vec![0x0F, ty, 0x00, 0x01];
    v.extend_from_slice(&(body.len() as u16).to_be_bytes());
    v.extend_from_slice(body);
    v
}

/// Page composition: time-out, version, state (0 normal, 1 acquisition, 2 mode change), regions.
fn pcs(time_out: u8, version: u8, state: u8, regions: &[(u8, u16, u16)]) -> Vec<u8> {
    let mut b = vec![time_out, version << 4 | state << 2 | 3];
    for &(id, x, y) in regions {
        b.extend_from_slice(&[id, 0xFF]);
        b.extend_from_slice(&x.to_be_bytes());
        b.extend_from_slice(&y.to_be_bytes());
    }
    seg(0x10, &b)
}

/// Region composition with one object reference per entry (basic object, `(id, x, y)`).
#[allow(clippy::too_many_arguments)]
fn rcs(
    id: u8,
    version: u8,
    fill: bool,
    w: u16,
    h: u16,
    depth: u8,
    clut: u8,
    bg: u8,
    objects: &[(u16, u16, u16)],
) -> Vec<u8> {
    let code = match depth {
        2 => 1,
        4 => 2,
        _ => 3,
    };
    let mut b = vec![id, version << 4 | u8::from(fill) << 3 | 7];
    b.extend_from_slice(&w.to_be_bytes());
    b.extend_from_slice(&h.to_be_bytes());
    b.push(code << 5 | code << 2 | 3);
    b.push(clut);
    b.extend_from_slice(&[bg, bg << 4 | (bg & 3) << 2 | 3]);
    for &(oid, x, y) in objects {
        b.extend_from_slice(&oid.to_be_bytes());
        b.extend_from_slice(&(x & 0x0FFF).to_be_bytes());
        b.extend_from_slice(&(0xF000 | (y & 0x0FFF)).to_be_bytes());
    }
    seg(0x11, &b)
}

/// CLUT definition entries: `(entry, flags 0x80/0x40/0x20, Some(full [y, cr, cb, t]) | None + reduced u16)`.
fn cds(id: u8, version: u8, entries: &[(u8, u8, [u8; 4], bool)]) -> Vec<u8> {
    let mut b = vec![id, version << 4 | 0x0F];
    for &(entry, flags, v, full) in entries {
        b.push(entry);
        if full {
            b.push(flags | 0x1E | 1);
            b.extend_from_slice(&v);
        } else {
            b.push(flags | 0x1E);
            let r = u16::from(v[0] >> 2) << 10
                | u16::from(v[1] >> 4) << 6
                | u16::from(v[2] >> 4) << 2
                | u16::from(v[3] >> 6);
            b.extend_from_slice(&r.to_be_bytes());
        }
    }
    seg(0x12, &b)
}

/// Pixel-coded object with the given top and bottom field data.
fn ods(id: u16, non_mod: bool, top: &[u8], bottom: &[u8]) -> Vec<u8> {
    let mut b = id.to_be_bytes().to_vec();
    b.push(1 << 4 | u8::from(non_mod) << 1 | 1);
    b.extend_from_slice(&(top.len() as u16).to_be_bytes());
    b.extend_from_slice(&(bottom.len() as u16).to_be_bytes());
    b.extend_from_slice(top);
    b.extend_from_slice(bottom);
    seg(0x13, &b)
}

fn dds(w: u16, h: u16, window: Option<(u16, u16, u16, u16)>) -> Vec<u8> {
    let mut b = vec![u8::from(window.is_some()) << 3 | 7];
    b.extend_from_slice(&(w - 1).to_be_bytes());
    b.extend_from_slice(&(h - 1).to_be_bytes());
    if let Some((x0, x1, y0, y1)) = window {
        for v in [x0, x1, y0, y1] {
            b.extend_from_slice(&v.to_be_bytes());
        }
    }
    seg(0x14, &b)
}

fn end() -> Vec<u8> {
    seg(0x80, &[])
}

/// One line of 4-bit pixel codes (all non-zero, coded one per nibble), end of string, end of line.
fn line4(codes: &[u8]) -> Vec<u8> {
    let mut nib: Vec<u8> = codes.to_vec();
    nib.extend_from_slice(&[0, 0]);
    if nib.len() % 2 == 1 {
        nib.push(0);
    }
    let mut v = vec![0x11];
    v.extend(nib.chunks(2).map(|c| c[0] << 4 | c[1]));
    v.push(0xF0);
    v
}

/// One line of 2-bit pixel codes (non-zero), end of string, end of line.
fn line2(codes: &[u8]) -> Vec<u8> {
    let mut bits: Vec<u8> = codes.to_vec();
    bits.extend_from_slice(&[0, 0, 0, 0]); // 00 0 0 00: end of string
    while !bits.len().is_multiple_of(4) {
        bits.push(0);
    }
    let mut v = vec![0x10];
    v.extend(
        bits.chunks(4)
            .map(|c| c[0] << 6 | c[1] << 4 | c[2] << 2 | c[3]),
    );
    v.push(0xF0);
    v
}

/// One line of 8-bit pixel codes (non-zero), end of string, end of line.
fn line8(codes: &[u8]) -> Vec<u8> {
    let mut v = vec![0x12];
    v.extend_from_slice(codes);
    v.extend_from_slice(&[0, 0, 0xF0]);
    v
}

fn packet(parts: &[Vec<u8>]) -> Vec<u8> {
    let mut v = vec![0x20, 0x00];
    for p in parts {
        v.extend_from_slice(p);
    }
    v.push(0xFF);
    v
}

/// A complete one-region 4-bit display set: region 1 (4x2) at (10, 20), CLUT 1 entry 1 set.
fn basic_set(version: u8) -> Vec<u8> {
    packet(&[
        pcs(5, version, 2, &[(1, 10, 20)]),
        rcs(1, version, true, 4, 2, 4, 1, 0, &[(1, 0, 0)]),
        cds(1, version, &[(1, 0x40, [235, 128, 128, 0], true)]),
        ods(1, false, &line4(&[1, 2, 3, 4]), &line4(&[5, 6, 7, 8])),
        end(),
    ])
}

fn decode(d: &mut Decoder, pkt: &[u8]) -> Event {
    d.decode(pkt).expect("decode").expect("event")
}

// ------------------------------------------------------------------ segment types

#[test]
fn basic_set_gives_one_rect() {
    let mut d = Decoder::new();
    let e = decode(&mut d, &basic_set(0));
    assert_eq!(
        (e.start_ms, e.end_ms, e.canvas_w, e.canvas_h),
        (0, 5000, 720, 576)
    );
    assert_eq!(e.rects.len(), 1);
    let r = &e.rects[0];
    assert_eq!((r.x, r.y, r.w, r.h), (10, 20, 4, 2));
    assert_eq!(r.indices, [1, 2, 3, 4, 5, 6, 7, 8]);
    assert_eq!(r.palette.len(), 16);
    assert_eq!(r.palette[1], 0xFFFF_FFFF, "Y 235 grey is white");
    assert_eq!(
        r.palette[2],
        default_clut(1).c4[2],
        "undefined entries keep the default CLUT"
    );
}

#[test]
fn clear_and_page_time_out() {
    let mut d = Decoder::new();
    decode(&mut d, &basic_set(0));
    let e = decode(&mut d, &packet(&[pcs(0, 1, 0, &[]), end()]));
    assert!(e.rects.is_empty());
    assert_eq!(e.end_ms, 0);
    // A repeated page version is ignored entirely: the time-out of version 1 stays.
    let e = decode(&mut d, &packet(&[pcs(9, 1, 0, &[(1, 0, 0)]), end()]));
    assert!(e.rects.is_empty());
    assert_eq!(e.end_ms, 0);
    let e = decode(&mut d, &packet(&[pcs(255, 2, 0, &[(1, 0, 0)]), end()]));
    assert_eq!((e.end_ms, e.rects.len()), (255_000, 1));
}

#[test]
fn display_definition_is_sticky_and_reset_drops_it() {
    let mut d = Decoder::new();
    let mut p = basic_set(0);
    let dd = dds(1920, 1080, Some((100, 1819, 800, 1079)));
    p.splice(2..2, dd);
    let e = decode(&mut d, &p);
    assert_eq!((e.canvas_w, e.canvas_h), (1920, 1080));
    assert_eq!((e.rects[0].x, e.rects[0].y), (110, 820));
    let e = decode(&mut d, &basic_set(1));
    assert_eq!((e.canvas_w, e.canvas_h, e.rects[0].y), (1920, 1080, 820));
    d.reset();
    let e = decode(&mut d, &basic_set(0));
    assert_eq!((e.canvas_w, e.canvas_h, e.rects[0].y), (720, 576, 20));
}

#[test]
fn depths_and_map_tables() {
    let mut d = Decoder::new();
    // 2-bit region, 2-bit strings.
    let e = decode(
        &mut d,
        &packet(&[
            pcs(0, 0, 2, &[(1, 0, 0)]),
            rcs(1, 0, true, 3, 1, 2, 1, 0, &[(1, 0, 0)]),
            cds(1, 0, &[(3, 0x80, [16, 128, 128, 0], true)]),
            ods(1, false, &line2(&[1, 2, 3]), &[]),
            end(),
        ]),
    );
    assert_eq!(
        (e.rects[0].palette.len(), e.rects[0].indices.as_slice()),
        (4, &[1u8, 2, 3][..])
    );
    assert_eq!(e.rects[0].palette[3], 0xFF00_0000);
    // 2-bit strings in a 4-bit region (default 2->4 map), then a custom map.
    let mut d = Decoder::new();
    let mut top = line2(&[1, 2, 3]);
    let mut custom = vec![0x20, 0x12, 0x3F];
    custom.extend(line2(&[1, 2, 3]));
    top.truncate(top.len() - 1); // stay on the first line for the bottom-field test below
    let e = decode(
        &mut d,
        &packet(&[
            pcs(0, 0, 2, &[(1, 0, 0)]),
            rcs(1, 0, true, 3, 2, 4, 1, 0, &[(1, 0, 0)]),
            cds(1, 0, &[]),
            ods(1, false, &top, &custom),
            end(),
        ]),
    );
    assert_eq!(e.rects[0].indices, [7, 8, 0xF, 2, 3, 0xF]);
    // 8-bit region: 8-bit and 4-bit (default 4->8 map) strings.
    let mut d = Decoder::new();
    let e = decode(
        &mut d,
        &packet(&[
            pcs(0, 0, 2, &[(1, 0, 0)]),
            rcs(1, 0, true, 2, 2, 8, 1, 0, &[(1, 0, 0)]),
            cds(1, 0, &[(200, 0x20, [16, 128, 128, 0], true)]),
            ods(1, false, &line8(&[200, 9]), &line4(&[1, 2])),
            end(),
        ]),
    );
    let r = &e.rects[0];
    assert_eq!(
        (r.palette.len(), r.indices.as_slice()),
        (256, &[200u8, 9, 0x11, 0x22][..])
    );
    assert_eq!(r.palette[200], 0xFF00_0000);
    assert_eq!(r.palette[9], default_clut(1).c8[9]);
}

#[test]
fn reverse_page_order_and_undrawn_regions() {
    let mut d = Decoder::new();
    let e = decode(
        &mut d,
        &packet(&[
            pcs(0, 0, 2, &[(1, 0, 0), (2, 0, 10), (3, 0, 20)]),
            rcs(1, 0, true, 2, 1, 4, 1, 0, &[(1, 0, 0)]),
            rcs(2, 0, true, 2, 1, 4, 1, 3, &[]),
            rcs(3, 0, true, 2, 1, 4, 1, 0, &[(1, 0, 0)]),
            cds(1, 0, &[]),
            ods(1, false, &line4(&[4, 5]), &[]),
            end(),
        ]),
    );
    let ys: Vec<i32> = e.rects.iter().map(|r| r.y).collect();
    assert_eq!(
        ys,
        [20, 0],
        "region 2 has no object: no rect; order reversed"
    );
}

#[test]
fn acquisition_point_drops_the_epoch() {
    let mut d = Decoder::new();
    decode(&mut d, &basic_set(0));
    // Acquisition point resending only the page: region 1 is gone, nothing to show.
    let e = decode(&mut d, &packet(&[pcs(0, 1, 1, &[(1, 0, 0)]), end()]));
    assert!(e.rects.is_empty());
}

// ------------------------------------------------------------------ standard vs FFmpeg (kept on purpose)

#[test]
fn no_clut_segment_uses_the_default_clut() {
    for depth in [2u8, 4, 8] {
        let mut d = Decoder::new();
        let e = decode(
            &mut d,
            &packet(&[
                pcs(0, 0, 2, &[(1, 0, 0)]),
                rcs(1, 0, true, 1, 1, depth, 7, 0, &[(1, 0, 0)]),
                ods(1, false, &line2(&[1]), &[]),
                end(),
            ]),
        );
        let c = default_clut(7);
        let want: Vec<u32> = match depth {
            2 => c.c2.to_vec(),
            4 => c.c4.to_vec(),
            _ => c.c8.to_vec(),
        };
        assert_eq!(e.rects[0].palette, want, "depth {depth}");
    }
    let c = default_clut(0);
    assert_eq!(c.c4[1], 0xFFFF_0000);
    assert_eq!(c.c4[9], 0xFF7F_0000);
    assert_eq!(c.c8[1], 0x3FFF_0000);
}

#[test]
fn last_reduced_clut_entry_is_applied() {
    let mut d = Decoder::new();
    let e = decode(
        &mut d,
        &packet(&[
            pcs(0, 0, 2, &[(1, 0, 0)]),
            rcs(1, 0, true, 1, 1, 4, 1, 0, &[(1, 0, 0)]),
            cds(
                1,
                0,
                &[
                    (2, 0x40, [16, 128, 128, 0], true),
                    (15, 0x40, [16, 128, 128, 0], false),
                ],
            ),
            ods(1, false, &line4(&[15]), &[]),
            end(),
        ]),
    );
    assert_eq!(e.rects[0].palette[15], 0xFF00_0000);
    // Reduced Y = 0 is transparent but keeps its colour.
    assert_eq!(ycc_to_argb(0, 240, 128, 0) >> 24, 0);
    assert_ne!(ycc_to_argb(0, 240, 128, 0) & 0xFF_FFFF, 0);
}

#[test]
fn non_modifying_colour_advances_x() {
    let mut d = Decoder::new();
    let e = decode(
        &mut d,
        &packet(&[
            pcs(0, 0, 2, &[(1, 0, 0)]),
            rcs(1, 0, true, 4, 1, 4, 1, 0, &[(1, 0, 0), (2, 0, 0)]),
            cds(1, 0, &[]),
            ods(1, false, &line4(&[2, 2, 2, 2]), &[]),
            ods(2, true, &line4(&[1, 3, 1, 4]), &[]),
            end(),
        ]),
    );
    assert_eq!(e.rects[0].indices, [2, 3, 2, 4]);
}

#[test]
fn canvas_without_page_composition_is_720x576() {
    let mut d = Decoder::new();
    let e = decode(&mut d, &packet(&[ods(1, false, &line4(&[1]), &[]), end()]));
    assert_eq!((e.canvas_w, e.canvas_h, e.rects.len()), (720, 576, 0));
}

// ------------------------------------------------------------------ packets

#[test]
fn split_set_and_set_without_end() {
    let mut d = Decoder::new();
    let full = basic_set(0);
    let mut no_end = full.clone();
    no_end.truncate(full.len() - 1 - end().len());
    assert!(
        d.decode(&no_end).unwrap().is_some(),
        "all four segments without END: shown"
    );

    let mut d = Decoder::new();
    let first = packet(&[
        pcs(5, 0, 2, &[(1, 10, 20)]),
        rcs(1, 0, true, 4, 2, 4, 1, 0, &[(1, 0, 0)]),
    ]);
    assert_eq!(d.decode(&first), Ok(None));
    // Without the 0x20 0x00 prefix, as FFmpeg's demuxers hand it over.
    let second = packet(&[
        ods(1, false, &line4(&[1, 2, 3, 4]), &line4(&[5, 6, 7, 8])),
        end(),
    ]);
    let e = decode(&mut d, &second[2..]);
    assert_eq!(e.rects[0].indices, [1, 2, 3, 4, 5, 6, 7, 8]);
}

#[test]
fn malformed_segments_are_data_errors() {
    let mut d = Decoder::new();
    // Segment length past the packet end.
    let mut p = basic_set(0);
    p.truncate(p.len() - 10);
    assert_eq!(d.decode(&p), Err(Error::Data));
    // Earlier segments stay applied: the page and region are in place.
    let e = decode(
        &mut d,
        &packet(&[ods(1, false, &line4(&[1, 2, 3, 4]), &[]), end()]),
    );
    assert_eq!(e.rects.len(), 1);
    for bad in [
        seg(0x10, &[0]),
        seg(0x11, &[1, 0, 0, 4, 0, 2]),
        rcs(1, 0, true, 0, 2, 4, 1, 0, &[]),
        seg(0x11, &[1, 0x0F, 0, 4, 0, 2, 0, 1, 0, 0]), // depth 0
        seg(0x12, &[1]),
        seg(0x12, &[1, 0, 1, 0x40 | 1, 16]), // truncated full entry
        seg(0x13, &[0, 1]),
        seg(0x13, &[0, 1, 0x10, 0, 9, 0, 0, 1]), // top field length past the end
        seg(0x14, &[0x0F, 0, 1]),
        seg(0x14, &[0x0F, 0, 1, 0, 1, 0, 0]), // window flag without the window
    ] {
        let mut d = Decoder::new();
        assert_eq!(
            d.decode(&packet(std::slice::from_ref(&bad))),
            Err(Error::Data),
            "{bad:02x?}"
        );
    }
    // An event completed before a bad segment is still returned.
    let mut d = Decoder::new();
    let mut p = basic_set(0);
    p.pop();
    p.extend(seg(0x10, &[0]));
    assert!(d.decode(&p).unwrap().is_some());
}

#[test]
fn caps_reject_oversized_regions() {
    let mut d = Decoder::new();
    let p = packet(&[rcs(1, 0, true, 4097, 2, 4, 1, 0, &[])]);
    assert_eq!(d.decode(&p), Err(Error::Size));
    let p = packet(&[rcs(1, 0, true, 4, 2161, 4, 1, 0, &[])]);
    assert_eq!(d.decode(&p), Err(Error::Size));
    // 16 MiB in total: two 4096x2048 regions fit, a third does not.
    let p = packet(&[
        rcs(1, 0, false, 4096, 2048, 8, 1, 0, &[]),
        rcs(2, 0, false, 4096, 2048, 8, 1, 0, &[]),
    ]);
    assert_eq!(d.decode(&p), Ok(None));
    let p = packet(&[rcs(3, 0, false, 1, 1, 8, 1, 0, &[])]);
    assert_eq!(d.decode(&p), Err(Error::Size));
    // Resizing region 2 smaller frees room.
    let p = packet(&[
        rcs(2, 0, false, 1, 1, 8, 1, 0, &[]),
        rcs(3, 0, false, 1, 1, 8, 1, 0, &[]),
    ]);
    assert_eq!(d.decode(&p), Ok(None));
    // 64 regions and 64 CLUTs.
    let mut d = Decoder::new();
    let regions: Vec<Vec<u8>> = (0..64)
        .map(|i| rcs(i, 0, false, 1, 1, 4, 1, 0, &[]))
        .collect();
    assert_eq!(d.decode(&packet(&regions)), Ok(None));
    assert_eq!(
        d.decode(&packet(&[rcs(64, 0, false, 1, 1, 4, 1, 0, &[])])),
        Err(Error::Size)
    );
    let cluts: Vec<Vec<u8>> = (0..64).map(|i| cds(i, 0, &[])).collect();
    assert_eq!(d.decode(&packet(&cluts)), Ok(None));
    assert_eq!(d.decode(&packet(&[cds(64, 0, &[])])), Err(Error::Size));
    // Page compositions keep at most 64 regions, so an event never exceeds 64 rects.
    let many: Vec<(u8, u16, u16)> = (0..100).map(|i| (i, 0, 0)).collect();
    let e = decode(&mut d, &packet(&[pcs(0, 0, 0, &many), end()]));
    assert!(e.rects.len() <= MAX_RECTS);
}

// ------------------------------------------------------------------ C ABI

fn empty_event() -> BaleSubDvbEvent {
    BaleSubDvbEvent {
        start_ms: 7,
        end_ms: 7,
        canvas_w: 7,
        canvas_h: 7,
        rects: core::ptr::null(),
        count: -1,
        reserved: [7; 3],
    }
}

#[test]
fn c_abi_smoke_and_null_checks() {
    assert_eq!(bale_sub_dvb_abi_version(), 1);
    // SAFETY: test: data pointers come from arrays that outlive each call with their own lengths (or null with 0), and
    // every handle is created and destroyed once here.
    unsafe {
        assert!(bale_sub_dvb_create(core::ptr::null(), 5).is_null());
        let h = bale_sub_dvb_create([0u8, 1, 0, 1, 0x10].as_ptr(), 5);
        assert!(!h.is_null());
        let mut ev = empty_event();
        let p = basic_set(0);
        assert_eq!(
            bale_sub_dvb_decode(core::ptr::null_mut(), p.as_ptr(), p.len(), &mut ev),
            E_ARG
        );
        assert_eq!(bale_sub_dvb_decode(h, core::ptr::null(), 3, &mut ev), E_ARG);
        assert_eq!(
            bale_sub_dvb_decode(h, p.as_ptr(), p.len(), core::ptr::null_mut()),
            E_ARG
        );
        assert_eq!(bale_sub_dvb_decode(h, core::ptr::null(), 0, &mut ev), NONE);
        assert_eq!(bale_sub_dvb_decode(h, p.as_ptr(), p.len(), &mut ev), EVENT);
        assert_eq!(
            (
                ev.start_ms,
                ev.end_ms,
                ev.canvas_w,
                ev.canvas_h,
                ev.count,
                ev.reserved
            ),
            (0, 5000, 720, 576, 1, [0; 3])
        );
        let r = &*ev.rects;
        assert_eq!(
            (r.x, r.y, r.w, r.h, r.linesize, r.nb_colors),
            (10, 20, 4, 2, 4, 16)
        );
        assert_eq!(
            core::slice::from_raw_parts(r.indices, 8),
            [1, 2, 3, 4, 5, 6, 7, 8]
        );
        assert_eq!(*r.palette.add(1), 0xFFFF_FFFF);
        let clear = packet(&[pcs(0, 1, 0, &[]), end()]);
        assert_eq!(
            bale_sub_dvb_decode(h, clear.as_ptr(), clear.len(), &mut ev),
            EVENT
        );
        assert_eq!(ev.count, 0);
        assert!(ev.rects.is_null());
        let bad = packet(&[seg(0x10, &[0])]);
        assert_eq!(
            bale_sub_dvb_decode(h, bad.as_ptr(), bad.len(), &mut ev),
            E_DATA
        );
        let big = packet(&[rcs(1, 0, true, 5000, 2, 4, 1, 0, &[])]);
        assert_eq!(
            bale_sub_dvb_decode(h, big.as_ptr(), big.len(), &mut ev),
            E_SIZE
        );
        bale_sub_dvb_reset(h);
        bale_sub_dvb_reset(core::ptr::null_mut());
        assert_eq!(bale_sub_dvb_decode(h, p.as_ptr(), p.len(), &mut ev), EVENT);
        bale_sub_dvb_destroy(h);
        bale_sub_dvb_destroy(core::ptr::null_mut());
        let h = bale_sub_dvb_create(core::ptr::null(), 0);
        assert!(!h.is_null());
        bale_sub_dvb_destroy(h);
    }
}

#[test]
fn deterministic_mutation_fuzz_never_panics() {
    let seeds = [
        basic_set(0),
        packet(&[
            dds(1920, 1080, Some((0, 1919, 0, 1079))),
            pcs(3, 0, 2, &[(1, 0, 0), (2, 5, 5)]),
            rcs(1, 0, true, 16, 4, 8, 1, 2, &[(1, 0, 0), (2, 3, 1)]),
            rcs(2, 0, false, 8, 2, 2, 2, 1, &[(2, 1, 0)]),
            cds(
                1,
                0,
                &[
                    (1, 0xE0, [100, 90, 80, 10], true),
                    (2, 0xE0, [50, 60, 70, 192], false),
                ],
            ),
            ods(1, false, &line8(&[1, 2, 3]), &line4(&[1, 2])),
            ods(
                2,
                true,
                &[0x20, 0x12, 0x34, 0x21, 1, 2, 3, 4, 0x10, 0x5A, 0x00, 0xF0],
                &line2(&[3, 1]),
            ),
            end(),
        ]),
    ];
    let mut state = 0x9E37_79B9_7F4A_7C15u64;
    let mut rnd = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    // SAFETY: test: data pointers come from arrays that outlive each call with their own lengths (or null with 0), and
    // every handle is created and destroyed once here.
    unsafe {
        let h = bale_sub_dvb_create(core::ptr::null(), 0);
        for _ in 0..4000 {
            let mut p = seeds[(rnd() % 2) as usize].clone();
            for _ in 0..(rnd() % 8 + 1) {
                let i = (rnd() as usize) % p.len();
                match rnd() % 4 {
                    0 => p[i] = rnd() as u8,
                    1 => p[i] ^= 1 << (rnd() % 8),
                    2 => p.truncate(i.max(1)),
                    _ => p.insert(i, rnd() as u8),
                }
            }
            let mut ev = empty_event();
            let ret = bale_sub_dvb_decode(h, p.as_ptr(), p.len(), &mut ev);
            assert!([EVENT, NONE, E_DATA, E_SIZE].contains(&ret));
            if ret == EVENT {
                assert!((0..=MAX_RECTS as i32).contains(&ev.count));
                for k in 0..ev.count as usize {
                    let r = &*ev.rects.add(k);
                    assert!(matches!(r.nb_colors, 4 | 16 | 256));
                    assert!(r.w as usize <= MAX_REGION_W && r.h as usize <= MAX_REGION_H);
                    let idx = core::slice::from_raw_parts(r.indices, (r.w * r.h) as usize);
                    assert!(idx.iter().all(|&i| i32::from(i) < r.nb_colors));
                }
            }
            if rnd() % 50 == 0 {
                bale_sub_dvb_reset(h);
            }
        }
        bale_sub_dvb_destroy(h);
    }
}
