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
/// The first in Matroska, with a sample of silence in 7.1 and one in stereo.
const SOUNDS: &str = "\
    1a45dfa3a34286810142f7810142f2810442f381084282886d6174726f736b6142878104428581021853806701ffffffffffffff114d9b\
    74b1bf848f9754e24dbb8b53ab841549a96653ac81a14dbb8b53ab841654ae6b53ac81c14dbb8c53ab841254c36753ac8201b7ec010000\
    00000000620000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000\
    0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000001549a9669bbf84\
    1af5dfb02ad7b1830f42404d80844c6176665741844c6176661654ae6b40f0bf84f1c65489ae0100000000000052d7810173c588000000\
    00000000019c810022b59c83756e648881008685565f41563183810123e38383fe502ae08fb0820f00ba82087055b08455b9810163a292\
    810d0c000a0c0000006aefbfe1bdcaf90040ae010000000000003dd7810273c58800000000000000029c810022b59c83756e64868d415f\
    50434d2f494e542f4c4954838102e1919f8108b58840bf40000000000062648108ae0100000000000040d7810373c58800000000000000\
    039c810022b59c83756e64888100868d415f50434d2f494e542f4c4954838102e1919f8102b58840bf400000000000626481081254c367\
    debf84b786aee67373a963c08b63c588000000000000000267c89845a387454e434f44455244878b4c6176632070636d5f75387373a963\
    c08b63c588000000000000000367c89845a387454e434f44455244878b4c6176632070636d5f75381f43b6759fbf842748106be78100a3\
    8c820000808080808080808080a386830000808080";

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

impl File {
    fn of(hex: &str) -> Self {
        let bytes = (0..hex.len()).step_by(2);
        let bytes = bytes.map(|at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap());
        Self(bytes.collect())
    }
}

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
    let look = |file: &str| super::look(Some(ffmpeg), &File::of(file)).unwrap();
    let black = look(BLACK);
    assert_eq!(black.container, "ivf");
    assert_eq!(black.codec.as_deref(), Some("av1"));
    assert_eq!((black.width, black.height), (3840, 2160));
    assert_eq!((black.bit_depth, black.frame_rate), (8, Some(60.0)));
    assert_eq!(black.pixel_format.as_deref(), Some("yuv420p"));
    assert_eq!(black.audio_codec, None);
    assert!(black.sounds.is_empty());

    let hdr = look(HDR);
    assert_eq!(hdr.bit_depth, 10);
    assert_eq!(hdr.color_transfer.as_deref(), Some("smpte2084"));
    assert_eq!(hdr.color_primaries.as_deref(), Some("bt2020"));
    assert_eq!(hdr.color_space.as_deref(), Some("bt2020nc"));
}

#[test]
fn every_sound_of_a_film_is_listed() {
    let Some(ffmpeg) = installed() else { return };
    let film = super::look(Some(ffmpeg), &File::of(SOUNDS)).unwrap();
    assert_eq!(film.container, "matroska");
    let sound = |channels| SoundFacts {
        codec: Some("pcm_u8".to_owned()),
        channels: Some(channels),
    };
    assert_eq!(film.sounds, [sound(8), sound(2)]);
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
