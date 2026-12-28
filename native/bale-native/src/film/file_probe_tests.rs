//! The probe on real files, with the FFmpeg of this computer. Without its version 9 there is nothing to test it with.

use super::*;

/// One black AV1 picture of 3840x2160 at 60 a second, in IVF.
const BLACK: &str = "\
    444b49460000200041563031000f70083c00000001000000010000000000000037000000000000000000000012000a0c0000006aefbfe1\
    bdcaf90040322510009fe00000b0000003ad19cee30956ff7fd623f85339634edf8539faa1add4bfc0994a20";
/// One whose own header says 10 bits, PQ and BT.2020.
const HDR: &str = "\
    444b49460000200041563031200020003c0000000100000001000000000000001f000000000000000000000012000a0d0000000227fe6d\
    7ce848804820320c1000ff800002c0000002e5eb";

unsafe extern "C" {
    fn dlopen(name: Text, flags: i32) -> Pointer;
    fn dlsym(library: Pointer, name: Text) -> Pointer;
}

fn installed() -> Option<FFmpeg> {
    let names = [
        c"libavformat.so.63",
        c"libavcodec.so.63",
        c"libavutil.so.61",
    ];
    // SAFETY: libraries of this computer, which stay loaded.
    let loaded = names.map(|name| unsafe { dlopen(name.as_ptr(), 2) });
    if loaded.contains(&null_mut()) {
        return None;
    }
    let export = |name: &CStr| {
        // SAFETY: a loaded library and a name.
        let mut found = loaded
            .map(|library| unsafe { dlsym(library, name.as_ptr()) })
            .into_iter();
        let found = found.find(|function| !function.is_null())?;
        // SAFETY: the address of a function, whose arguments aren't known yet.
        Some(unsafe { std::mem::transmute::<Pointer, Export>(found) })
    };
    // SAFETY: FFmpeg's functions of those names.
    unsafe { FFmpeg::find(export) }
}

struct File(Vec<u8>);

impl Bytes for File {
    fn length(&self) -> u64 {
        self.0.len() as u64
    }

    fn read(&self, position: u64, buffer: &mut [u8]) -> Option<usize> {
        let rest = self.0.get(position as usize..).unwrap_or_default();
        let count = rest.len().min(buffer.len());
        buffer[..count].copy_from_slice(&rest[..count]);
        Some(count)
    }
}

struct Broken;

impl Bytes for Broken {
    fn length(&self) -> u64 {
        1_000
    }

    fn read(&self, _: u64, _: &mut [u8]) -> Option<usize> {
        None
    }
}

#[test]
fn a_picture_says_what_it_is() {
    let Some(ffmpeg) = installed() else { return };
    let look = |file: &str| {
        let bytes = (0..file.len()).step_by(2);
        let bytes = bytes.map(|at| u8::from_str_radix(&file[at..at + 2], 16).unwrap());
        let file = File(bytes.collect());
        super::look(Some(ffmpeg), &file).unwrap()
    };
    let black = look(BLACK);
    assert_eq!(black.container, "ivf");
    assert_eq!(black.codec.as_deref(), Some("av1"));
    assert_eq!((black.width, black.height), (3840, 2160));
    assert_eq!((black.bit_depth, black.frame_rate), (8, Some(60.0)));
    assert_eq!(black.pixel_format.as_deref(), Some("yuv420p"));
    assert_eq!(black.audio_codec, None);

    let hdr = look(HDR);
    assert_eq!(hdr.bit_depth, 10);
    assert_eq!(hdr.color_transfer.as_deref(), Some("smpte2084"));
    assert_eq!(hdr.color_primaries.as_deref(), Some("bt2020"));
    assert_eq!(hdr.color_space.as_deref(), Some("bt2020nc"));
}

#[test]
fn what_is_no_film_is_refused_in_words() {
    let Some(ffmpeg) = installed() else { return };
    let text = File(b"not a media file".to_vec());
    for refused in [
        super::look(Some(ffmpeg), &text),
        super::look(Some(ffmpeg), &Broken),
    ] {
        let why = refused.unwrap_err();
        assert!(
            why.starts_with("Debug file probe failed (FFmpeg -"),
            "{why}"
        );
    }
}

#[test]
fn another_ffmpeg_is_not_asked() {
    let why = super::look(None, &Broken).unwrap_err();
    assert_eq!(why, "Debug file probe requires the packaged FFmpeg 9 ABI.");
}
