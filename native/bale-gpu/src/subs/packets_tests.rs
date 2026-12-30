use super::*;
use crate::subs::bitmap;
use crate::subs::pgs_fixture::{fixture, object, pcs, segment};

/// The segments of a `.sup` as a film's packet has them: without the ten bytes of mark and times.
fn segments(sup: &[u8]) -> Vec<Vec<u8>> {
    let (mut rest, mut all) = (sup, Vec::new());
    while rest.len() >= 13 {
        let size = 13 + usize::from(u16::from_be_bytes([rest[11], rest[12]]));
        all.push(rest[10..size].to_vec());
        rest = &rest[size..];
    }
    all
}

fn raw(codec: u32, data: &[u8], pts_us: i64) -> BaleSubPacket {
    BaleSubPacket {
        struct_size: size_of::<BaleSubPacket>() as u32,
        codec,
        data: data.as_ptr(),
        size: data.len(),
        extradata: std::ptr::null(),
        extradata_size: 0,
        pts_us,
        duration_us: 0,
        video_w: 1920,
        video_h: 1040,
    }
}

fn copy(raw: &BaleSubPacket) -> Result<Packet, i32> {
    // SAFETY: the tests' pointers are valid or null.
    unsafe { Packet::copy_from(raw) }
}

fn pgs(data: &[u8], ms: i64) -> Packet {
    copy(&raw(1, data, ms * 1000)).unwrap()
}

/// The picture of `fixture` from 1000 ms on, and nothing from 3000 ms on. One packet for each set.
fn film() -> [Packet; 2] {
    let segments = segments(&fixture());
    let (shown, cleared) = segments.split_at(5);
    [pgs(&shown.concat(), 1000), pgs(&cleared.concat(), 3000)]
}

fn track(packets: impl IntoIterator<Item = Packet>) -> PacketTrack {
    let mut track = PacketTrack::default();
    packets.into_iter().for_each(|packet| track.push(packet));
    track
}

#[test]
fn the_struct_is_the_wrappers() {
    use std::mem::offset_of;
    assert_eq!(size_of::<BaleSubPacket>(), 64);
    assert_eq!(offset_of!(BaleSubPacket, codec), 4);
    assert_eq!(offset_of!(BaleSubPacket, data), 8);
    assert_eq!(offset_of!(BaleSubPacket, extradata), 24);
    assert_eq!(offset_of!(BaleSubPacket, pts_us), 40);
    assert_eq!(offset_of!(BaleSubPacket, duration_us), 48);
    assert_eq!(offset_of!(BaleSubPacket, video_w), 56);
    assert_eq!(offset_of!(BaleSubPacket, video_h), 60);
}

#[test]
fn a_packet_is_copied_or_refused() {
    let setup = *b"size: 720x480";
    let mut given = raw(2, &[1, 2, 3], i64::MIN);
    given.extradata = setup.as_ptr();
    given.extradata_size = setup.len();
    given.duration_us = -5;
    let packet = copy(&given).unwrap();
    assert_eq!(packet.codec, CodecId::DvdSubtitle);
    assert_eq!(
        (&packet.data[..], &packet.setup[..]),
        (&[1, 2, 3][..], &setup[..])
    );
    assert_eq!((packet.pts_us, packet.duration_us), (None, 0));
    assert_eq!(packet.video, Some((1920, 1040)));
    assert_eq!(copy(&raw(3, &[], 7)).unwrap().pts_us, Some(7));

    // SAFETY: null is refused before it is read.
    let nothing = unsafe { Packet::copy_from(std::ptr::null()) };
    assert_eq!(nothing, Err(E_POINTER));
    let changed = |change: fn(&mut BaleSubPacket)| {
        let mut given = raw(1, &[0], 0);
        change(&mut given);
        copy(&given)
    };
    assert_eq!(changed(|p| p.data = std::ptr::null()), Err(E_POINTER));
    assert_eq!(changed(|p| p.extradata_size = 1), Err(E_POINTER));
    assert_eq!(changed(|p| p.struct_size = 56), Err(E_INVALIDARG));
    assert_eq!(changed(|p| p.codec = 0), Err(E_INVALIDARG));
    assert_eq!(changed(|p| p.codec = 4), Err(E_INVALIDARG));
    assert_eq!(
        changed(|p| p.size = MAX_PACKET_BYTES + 1),
        Err(E_INVALIDARG)
    );
    assert_eq!(
        changed(|p| p.extradata_size = MAX_SETUP_BYTES + 1),
        Err(E_INVALIDARG)
    );
}

#[test]
fn a_picture_shows_from_its_time_to_the_next_set() {
    let mut track = track(film());
    assert_eq!((track.len(), track.is_empty()), (2, false));
    assert!(track.visible(999).is_none());
    assert_eq!(track.next_boundary(), Some(1000));

    let shown = track.visible(1000).unwrap();
    assert_eq!((shown.start_ms, shown.end_ms), (1000, None));
    assert_eq!(shown.canvas, Some((1920, 1080)));
    assert_eq!(shown.video, Some((1920, 1040)));
    let rect = &shown.rects[0];
    assert!(rect.forced);
    assert_eq!((rect.x, rect.y, rect.w, rect.h), (10, 20, 3, 2));
    // White, half-transparent black, white, and a line of white.
    let mut pixels = vec![255; 24];
    pixels[4..8].copy_from_slice(&[0, 0, 0, 128]);
    assert_eq!(*rect.rgba(), pixels);
    assert_eq!(rect.shown_rows(), [(0, 2)]);

    // The same picture is the same allocation: the overlay uploads it once.
    assert_eq!(track.next_boundary(), Some(3000));
    assert!(Arc::ptr_eq(&shown, &track.visible(2999).unwrap()));
    assert!(track.visible(3000).is_none());
    assert_eq!(track.next_boundary(), None);
}

#[test]
fn a_set_in_several_packets_of_one_time_is_one_picture() {
    let pieces = segments(&fixture());
    let packets = pieces[..5].iter().map(|piece| pgs(piece, 1000));
    let mut track = track(packets);
    assert!(track.visible(999).is_none());
    assert_eq!(track.visible(1000).unwrap().rects.len(), 1);
}

#[test]
fn the_clock_may_go_back() {
    let mut track = track(film());
    // After a skip it is late by the old place.
    assert!(track.visible(90_000).is_none());
    assert!(track.visible(500).is_none());
    let shown = track.visible(1500).unwrap();
    // While a film plays it corrects itself by a few ms.
    assert!(Arc::ptr_eq(&shown, &track.visible(1490).unwrap()));
    assert!(track.visible(3100).is_none());
    assert!(track.visible(2000).is_some());
}

#[test]
fn a_skip_and_another_stream_forget_the_packets() {
    let mut track = track(film());
    assert!(track.visible(1500).is_some());
    track.forget();
    assert!(track.is_empty());
    assert!(track.visible(1500).is_none());
    assert_eq!(track.next_boundary(), None);
    // The stream goes on with the same decoder.
    film().into_iter().for_each(|packet| track.push(packet));
    assert!(track.visible(1500).is_some());

    track.end();
    assert!(track.is_empty() && track.visible(1500).is_none());
    // Damaged ones and those of another format show nothing.
    track.push(copy(&raw(2, &[0xFF; 9], 0)).unwrap());
    assert!(track.visible(1500).is_none());
}

#[test]
fn a_damaged_packet_costs_only_its_own_picture() {
    let [first, clear] = film();
    let mut cut = segments(&pcs(2000, 0x80, &[0, 7, 0, 0, 0, 10, 0, 20], 1)).concat();
    cut.truncate(9);
    let mut again = segments(&object(2500, 7, 2, 1, &[1, 1, 0, 0])).concat();
    again.splice(
        0..0,
        segments(&pcs(2500, 0x80, &[0, 7, 0, 0, 0, 10, 0, 20], 1)).concat(),
    );
    again.extend(segments(&segment(0x14, 2500, &[0, 0, 1, 235, 128, 128, 255])).concat());
    again.extend(segments(&segment(0x80, 2500, &[])).concat());
    let mut track = track([first, pgs(&cut, 2000), pgs(&again, 2500), clear]);
    assert!(track.visible(1500).is_some());
    assert!(track.visible(2000).is_none());
    let shown = track.visible(2500).unwrap();
    assert_eq!((shown.start_ms, shown.rects[0].w), (2500, 2));
    assert!(track.visible(3000).is_none());
}

#[test]
fn a_picture_needs_the_pixels_of_its_size() {
    let pixels = |count: usize| Arc::new(vec![255; count]);
    assert!(Rect::from_rgba(-5, 3, 2, 1, pixels(8)).is_some());
    assert!(Rect::from_rgba(0, 0, 2, 1, pixels(7)).is_none());
    assert!(Rect::from_rgba(0, 0, 0, 1, pixels(0)).is_none());
    assert!(Rect::from_rgba(0, 0, crate::subs::MAX_FRAME_SIZE + 1, 1, pixels(8)).is_none());
}

#[test]
fn an_overlay_gets_the_packets_of_its_token() {
    use std::sync::Mutex;
    #[derive(Default)]
    struct Overlay(Mutex<Vec<Packet>>);
    impl bitmap::Sink for Overlay {
        fn push(&self, _: u64, _: Event) -> i32 {
            unreachable!()
        }
        fn push_packet(&self, _: u64, packet: Packet) -> i32 {
            self.0.lock().unwrap().push(packet);
            crate::subs::S_OK
        }
        fn replace(&self, _: u64, _: Vec<Event>, _: i64, _: i64) -> i32 {
            unreachable!()
        }
        fn flush(&self, _: u64) -> i32 {
            unreachable!()
        }
        fn unbound(&self, _: u64) {}
    }
    const TOKEN: u64 = 0x7061_636b;
    let given = raw(1, &[0x80, 0, 0], 5);
    // SAFETY: a valid packet.
    let push = || unsafe { crate::bale_sub_packets_push(TOKEN, &given) };
    assert_eq!(push(), bitmap::E_NOT_FOUND);
    let overlay = Arc::new(Overlay::default());
    let sink: Arc<dyn bitmap::Sink> = overlay.clone();
    bitmap::bind(TOKEN, &sink);
    assert_eq!(push(), crate::subs::S_OK);
    assert_eq!(overlay.0.lock().unwrap()[..], [copy(&given).unwrap()]);
    bitmap::unbind(&sink);
    assert_eq!(push(), bitmap::E_NOT_FOUND);
}
