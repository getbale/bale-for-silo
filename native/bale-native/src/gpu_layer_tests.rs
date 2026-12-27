//! The layer over functions that write down how they are called, and its declarations against native/bale-gpu's own.

use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::{Arc, Mutex};

use bale_core::player_subtitles::layer::{
    CaptionStats, Captions, Cover, DrawingLayer, Look, Overlay, OverlayStats, Style, Window,
};
use bale_core::player_subtitles::layout::{Layout, Panel};

use super::{CaptionFunctions, GpuLayer, Libraries, Missing, Pointer, SubtitleFunctions};

thread_local! {
    static CALLS: RefCell<Vec<String>> = RefCell::default();
    /// What every function answers.
    static ANSWER: std::cell::Cell<i32> = const { std::cell::Cell::new(0) };
}

const REFUSED: i32 = 0x8000_4005_u32 as i32;

fn called(call: String) -> i32 {
    CALLS.with_borrow_mut(|calls| calls.push(call));
    ANSWER.get()
}

fn calls() -> Vec<String> {
    CALLS.take()
}

fn name(object: Pointer) -> usize {
    object as usize
}

/// # Safety
/// `text` points to `length` readable bytes.
unsafe fn read(text: *const u8, length: usize) -> String {
    // SAFETY: the caller's promise.
    String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(text, length) }).into_owned()
}

/// # Safety
/// `made` is writable.
unsafe fn make(made: *mut Pointer, object: usize) {
    if ANSWER.get() >= 0 {
        // SAFETY: the caller's promise.
        unsafe { made.write(object as *mut c_void) };
    }
}

unsafe extern "C" fn create(panel: Pointer, width: u32, height: u32, made: *mut Pointer) -> i32 {
    // SAFETY: the layer's output.
    unsafe { make(made, 7) };
    called(format!("create {} {width}x{height}", name(panel)))
}
#[allow(clippy::too_many_arguments)]
unsafe extern "C" fn set_layout(
    overlay: Pointer,
    width: u32,
    height: u32,
    scale_x: f32,
    scale_y: f32,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
) -> i32 {
    let overlay = name(overlay);
    called(format!(
        "layout {overlay} {width}x{height} {scale_x} {scale_y} {x} {y} {w} {h}"
    ))
}
unsafe extern "C" fn set_cover(overlay: Pointer, reach: f32, rise: f32, time: u32) -> i32 {
    called(format!("cover {} {reach} {rise} {time}", name(overlay)))
}
unsafe extern "C" fn load(
    overlay: Pointer,
    format: u32,
    text: *const u8,
    length: usize,
    look: *const Look,
    font: *const u8,
    font_length: usize,
) -> i32 {
    // SAFETY: what the layer gives is readable.
    let (text, look, font) = unsafe { (read(text, length), *look, read(font, font_length)) };
    let (overlay, size) = (name(overlay), look.font_size);
    called(format!("load {overlay} {format} {text} {size} {font}"))
}
unsafe extern "C" fn add_font(
    overlay: Pointer,
    font: *const u8,
    font_length: usize,
    data: *const u8,
    length: usize,
) -> i32 {
    // SAFETY: what the layer gives is readable.
    let (font, data) = unsafe { (read(font, font_length), read(data, length)) };
    called(format!("font {} {font} {data}", name(overlay)))
}
unsafe extern "C" fn clear(overlay: Pointer) -> i32 {
    called(format!("clear {}", name(overlay)))
}
unsafe extern "C" fn bind(overlay: Pointer, token: u64) -> i32 {
    called(format!("bind {} {token}", name(overlay)))
}
unsafe extern "C" fn set_clock(overlay: Pointer, position: i64, rate: f64, playing: u32) -> i32 {
    called(format!(
        "clock {} {position} {rate} {playing}",
        name(overlay)
    ))
}
unsafe extern "C" fn stats(_: Pointer, stats: *mut OverlayStats) -> i32 {
    // SAFETY: the layer's output.
    unsafe { (*stats).events = 3 };
    ANSWER.get()
}
unsafe extern "C" fn destroy(overlay: Pointer) {
    called(format!("destroy {}", name(overlay)));
}
unsafe extern "C" fn decode(
    data: *const u8,
    length: usize,
    end: i64,
    width: u32,
    height: u32,
    made: *mut Pointer,
) -> i32 {
    // SAFETY: what the layer gives is readable, and its output writable.
    let data = unsafe {
        make(made, 8);
        read(data, length)
    };
    called(format!("decode {data} {end} {width}x{height}"))
}
unsafe extern "C" fn bind_window(token: u64, window: Pointer, position: i64) -> i32 {
    called(format!("show {} {token} {position}", name(window)))
}
unsafe extern "C" fn destroy_window(window: Pointer) {
    called(format!("destroy {}", name(window)));
}

unsafe extern "C" fn create_captions(made: *mut Pointer) -> i32 {
    // SAFETY: the layer's output.
    unsafe { make(made, 9) };
    called("create captions".to_owned())
}
unsafe extern "C" fn register(captions: Pointer, token: u64) -> i32 {
    called(format!("register {} {token}", name(captions)))
}
unsafe extern "C" fn select(captions: Pointer, channel: u32, service: u32) -> i32 {
    called(format!("select {} {channel} {service}", name(captions)))
}
unsafe extern "C" fn seen(_: Pointer) -> u32 {
    0x105
}
unsafe extern "C" fn caption_stats(_: Pointer, stats: *mut CaptionStats) -> i32 {
    // SAFETY: the layer's output.
    unsafe { (*stats).cues = 4 };
    ANSWER.get()
}
unsafe extern "C" fn attach(
    captions: Pointer,
    overlay: Pointer,
    look: *const Look,
    font: *const u8,
    font_length: usize,
    flags: u32,
) -> i32 {
    // SAFETY: what the layer gives is readable.
    let (look, font) = unsafe { (*look, read(font, font_length)) };
    let (captions, overlay) = (name(captions), name(overlay));
    called(format!(
        "attach {captions} {overlay} {} {font} {flags}",
        look.font_size
    ))
}
unsafe extern "C" fn detach(captions: Pointer) -> i32 {
    called(format!("detach {}", name(captions)))
}
unsafe extern "C" fn destroy_captions(captions: Pointer) {
    called(format!("destroy {}", name(captions)));
}

const BOTH: Libraries = Libraries {
    subtitles: || {
        Ok(SubtitleFunctions {
            bale_sub_overlay_create: create,
            bale_sub_overlay_set_layout: set_layout,
            bale_sub_overlay_set_cover: set_cover,
            bale_sub_overlay_load_text_styled: load,
            bale_sub_overlay_add_font: add_font,
            bale_sub_overlay_clear: clear,
            bale_sub_overlay_bind_bitmaps: bind,
            bale_sub_overlay_set_clock: set_clock,
            bale_sub_overlay_stats: stats,
            bale_sub_overlay_destroy: destroy,
            bale_sub_pgs_decode: decode,
            bale_sub_pgs_bind: bind_window,
            bale_sub_pgs_destroy: destroy_window,
        })
    },
    captions: || {
        Ok(CaptionFunctions {
            bale_cc_create: create_captions,
            bale_cc_register: register,
            bale_cc_select: select,
            bale_cc_seen: seen,
            bale_cc_stats: caption_stats,
            bale_cc_attach: attach,
            bale_cc_detach: detach,
            bale_cc_destroy: destroy_captions,
        })
    },
};

type Lines = Arc<Mutex<Vec<String>>>;

fn layer(panel: usize, libraries: Libraries) -> (GpuLayer, Lines) {
    let lines = Lines::default();
    let log = lines.clone();
    let log = Arc::new(move |line: &str| log.lock().unwrap().push(line.to_owned()));
    // SAFETY: the functions above only take the panel's number.
    let layer = unsafe { GpuLayer::new(panel as *mut c_void, libraries, log) };
    (layer, lines)
}

fn logged(lines: &Lines) -> Vec<String> {
    std::mem::take(&mut lines.lock().unwrap())
}

fn hd() -> Layout {
    Layout::of(&Panel {
        width: 960.0,
        height: 540.0,
        scale_x: 2.0,
        scale_y: 2.0,
        video_width: 1440,
        video_height: 1080,
    })
}

fn style() -> Style {
    Style {
        look: Look {
            font_size: 56,
            ..Look::default()
        },
        font: "Inter".to_owned(),
    }
}

#[test]
fn an_overlay_is_laid_out_as_it_is_made_and_says_when_it_goes() {
    let (layer, log) = layer(5, BOTH);
    let overlay = layer.overlay(&hd()).unwrap();
    assert_eq!(
        calls(),
        [
            "create 5 1920x1080",
            "layout 7 1920x1080 2 2 240 0 1440 1080"
        ]
    );
    assert_eq!(logged(&log), ["Subtitle overlay: created 1920x1080"]);
    drop(overlay);
    assert_eq!(calls(), ["destroy 7"]);
    assert_eq!(logged(&log), ["Subtitle overlay: destroyed"]);
}

/// Before the first layout, an overlay can still be made.
#[test]
fn a_panel_without_a_size_gets_an_overlay_of_one_pixel() {
    let (layer, log) = layer(5, BOTH);
    let overlay = layer.overlay(&Layout::of(&Panel::default())).unwrap();
    assert_eq!(calls(), ["create 5 1x1", "layout 7 1x1 1 1 0 0 1 1"]);
    assert_eq!(logged(&log), ["Subtitle overlay: created 1x1"]);
    drop(overlay);
}

#[test]
fn an_overlay_gets_everything_it_is_told() {
    let (layer, log) = layer(5, BOTH);
    let overlay = layer.overlay(&hd()).unwrap();
    calls();
    let cover = Cover {
        reach: 216.0,
        rise: 190.0,
    };
    overlay.set_cover(cover, 160);
    overlay.add_font("Serif", b"glyphs");
    overlay.load_text(2, b"WEBVTT", &style());
    overlay.set_clock(-1500, 1.25, true);
    overlay.bind_pictures(12);
    overlay.clear();
    let expected = [
        "cover 7 216 190 160",
        "font 7 Serif glyphs",
        "load 7 2 WEBVTT 56 Inter",
        "clock 7 -1500 1.25 1",
        "bind 7 12",
        "clear 7",
    ];
    assert_eq!(calls(), expected);
    assert_eq!(overlay.stats().unwrap().events, 3);
    assert_eq!(logged(&log), ["Subtitle overlay: created 1920x1080"]);
}

#[test]
fn a_text_without_a_byte_is_refused_here() {
    let (layer, log) = layer(5, BOTH);
    let overlay = layer.overlay(&hd()).unwrap();
    calls();
    logged(&log);
    assert_eq!(overlay.load_text(0, b"", &style()), 0x8007_0057_u32 as i32);
    assert_eq!(calls(), Vec::<String>::new());
    assert_eq!(logged(&log), Vec::<String>::new());
}

#[test]
fn every_call_that_fails_is_logged_by_its_name_and_number() {
    let (layer, log) = layer(5, BOTH);
    let overlay = layer.overlay(&hd()).unwrap();
    let captions = layer.captions().unwrap();
    logged(&log);
    ANSWER.set(REFUSED);
    let cover = Cover {
        reach: 0.0,
        rise: 0.0,
    };
    assert_eq!(overlay.set_layout(&hd()), REFUSED);
    assert_eq!(overlay.set_cover(cover, 0), REFUSED);
    assert_eq!(overlay.load_text(0, b"text", &style()), REFUSED);
    assert_eq!(overlay.add_font("", b"glyphs"), REFUSED);
    assert_eq!(overlay.clear(), REFUSED);
    assert_eq!(overlay.bind_pictures(1), REFUSED);
    assert_eq!(overlay.set_clock(0, 1.0, false), REFUSED);
    assert_eq!(overlay.stats(), None);
    let names = "layout,cover,load,font,clear,bind bitmaps,clock,stats".split(',');
    let line = |name| format!("Subtitle overlay: {name} FAILS 0x80004005");
    assert_eq!(logged(&log), names.map(line).collect::<Vec<_>>());

    assert_eq!(captions.register(1), REFUSED);
    assert_eq!(captions.select(1), REFUSED);
    assert_eq!(captions.detach(), REFUSED);
    assert_eq!(captions.stats(), None);
    assert_eq!(captions.attach(&overlay, &style()), REFUSED);
    let expected = [
        "Closed captions: register FAILS 0x80004005",
        "Closed captions: select FAILS 0x80004005",
        "Closed captions: detach FAILS 0x80004005",
        "Closed captions: stats FAILS 0x80004005",
        "Closed captions: attach FAILS 0x80004005",
        "Subtitle overlay: captions FAILS 0x80004005",
    ];
    assert_eq!(logged(&log), expected);
}

#[test]
fn captions_are_decoded_and_drawn_with_their_own_colours() {
    let (layer, log) = layer(5, BOTH);
    let overlay = layer.overlay(&hd()).unwrap();
    let captions = layer.captions().unwrap();
    calls();
    logged(&log);
    captions.register(42);
    captions.select(3);
    captions.attach(&overlay, &style());
    captions.detach();
    assert_eq!(captions.seen(), 0x105);
    assert_eq!(captions.stats().unwrap().cues, 4);
    drop(captions);
    let expected = [
        "register 9 42",
        "select 9 3 0",
        "attach 9 7 56 Inter 0",
        "detach 9",
        "destroy 9",
    ];
    assert_eq!(calls(), expected);
    assert_eq!(logged(&log), Vec::<String>::new());
}

/// Who asked for the window logs its failure, by the stage at which it is needed.
#[test]
fn a_window_is_decoded_shown_and_given_back_without_a_line() {
    let (layer, log) = layer(5, BOTH);
    let decode = layer.window_decoder();
    let window = decode(b"PG", 60_000, (1920, 1080)).unwrap();
    assert_eq!(window.bind(6, 1500), 0);
    drop(window);
    let expected = ["decode PG 60000 1920x1080", "show 8 6 1500", "destroy 8"];
    assert_eq!(calls(), expected);
    ANSWER.set(REFUSED);
    assert!(decode(b"PG", 60_000, (0, 0)).is_none());
    assert_eq!(logged(&log), Vec::<String>::new());
}

#[test]
fn what_cant_be_made_is_logged_and_there_is_none() {
    let (layer, log) = layer(5, BOTH);
    ANSWER.set(REFUSED);
    assert!(layer.overlay(&hd()).is_none());
    assert!(layer.captions().is_none());
    let expected = [
        "Subtitle overlay: create FAILS 0x80004005",
        "Closed captions: create FAILS 0x80004005",
    ];
    assert_eq!(logged(&log), expected);
    ANSWER.set(0);
    let (layer, log) = self::layer(0, BOTH);
    assert!(layer.overlay(&hd()).is_none());
    let expected = ["Subtitle overlay: panel pointer unavailable; disabled"];
    assert_eq!(logged(&log), expected);
}

#[test]
fn without_the_right_library_there_are_no_subtitles() {
    let missing = [
        (
            Libraries {
                subtitles: || Err(Missing::Library),
                captions: || Err(Missing::Library),
            },
            [
                "Subtitle overlay: create FAILS (DllNotFoundException 0x80131524)",
                "Closed captions: create FAILS (DllNotFoundException 0x80131524)",
            ],
        ),
        (
            Libraries {
                subtitles: || Err(Missing::Function),
                captions: || Err(Missing::Function),
            },
            [
                "Subtitle overlay: create FAILS (EntryPointNotFoundException 0x80131523)",
                "Closed captions: create FAILS (EntryPointNotFoundException 0x80131523)",
            ],
        ),
        (
            Libraries {
                subtitles: || Err(Missing::Abi(4)),
                captions: || Err(Missing::Abi(2)),
            },
            [
                "Subtitle overlay: ABI 4 (expected 5); disabled",
                "Closed captions: ABI 2 (expected 1); disabled",
            ],
        ),
    ];
    for (libraries, expected) in missing {
        let (layer, log) = layer(5, libraries);
        assert!(layer.overlay(&hd()).is_none());
        assert!(layer.captions().is_none());
        assert!(layer.window_decoder()(b"PG", 0, (0, 0)).is_none());
        assert_eq!(logged(&log), expected);
        assert_eq!(calls(), Vec::<String>::new());
    }
}

#[test]
fn a_library_without_one_of_the_functions_has_none_of_use() {
    unsafe extern "system" fn any() -> isize {
        0
    }
    // SAFETY: nothing calls what is found.
    let (all, most) = unsafe {
        (
            SubtitleFunctions::find(|_| Some(any)),
            SubtitleFunctions::find(|name| (name != c"bale_sub_pgs_bind").then_some(any)),
        )
    };
    assert!(all.is_some());
    assert!(most.is_none());
}

mod declarations {
    use super::super::{CAPTIONS_ABI, SUBTITLES_ABI};
    use super::*;

    const GPU: &str = include_str!("../../bale-gpu/src/lib.rs");
    const GPU_SUBTITLES: &str = include_str!("../../bale-gpu/src/subs/mod.rs");
    const GPU_CAPTIONS: &str = include_str!("../../bale-gpu/src/subs/cc/mod.rs");
    const GPU_STYLES: &str = include_str!("../../bale-gpu/src/subs/convert/ass_writer.rs");
    const LAYER: &str = include_str!("../../bale-core/src/player_subtitles/layer.rs");
    const CAPTION_RULES: &str = include_str!("../../bale-core/src/player_subtitles/captions.rs");
    const PACKAGE_CHECK: &str = include_str!("../../../.github/workflows/ci.yml");

    fn between<'a>(text: &'a str, start: &str, end: &str) -> &'a str {
        let (_, rest) = text.split_once(start).unwrap_or_else(|| panic!("{start}"));
        rest.split_once(end).unwrap().0
    }

    /// A type as the C ABI sees it.
    fn kind(rust: &str) -> &str {
        match rust.trim() {
            pointer if pointer.starts_with('*') || pointer == "Pointer" => "pointer",
            number => number,
        }
    }

    fn compare(functions: &[(&str, &[&str], &str)]) {
        for (name, takes, answers) in functions {
            let declared = between(GPU, &format!("extern \"C\" fn {name}("), "{");
            let (arguments, answer) = declared.split_once(')').unwrap();
            let arguments = arguments
                .split(',')
                .filter(|argument| !argument.trim().is_empty());
            let argument = |argument: &'static str| kind(argument.split_once(':').unwrap().1);
            let arguments: Vec<_> = arguments.map(argument).collect();
            let takes: Vec<_> = takes.iter().map(|argument| kind(argument)).collect();
            assert_eq!(takes, arguments, "{name}");
            assert_eq!(*answers, answer.trim().trim_start_matches("-> "), "{name}");
        }
    }

    #[test]
    fn the_functions_are_those_of_bale_gpu() {
        compare(SubtitleFunctions::SIGNATURES);
        compare(CaptionFunctions::SIGNATURES);
        assert!(GPU_SUBTITLES.contains(&format!("SUB_ABI_VERSION: u32 = {SUBTITLES_ABI};")));
        assert!(GPU_CAPTIONS.contains(&format!("CC_ABI_VERSION: u32 = {CAPTIONS_ABI};")));
    }

    /// FFmpegInteropX's tap calls the other two, and the version (its README, "In-band caption packet tap"). The check of
    /// the built package wants every one.
    #[test]
    fn every_function_for_captions_is_called_by_the_layer_or_the_tap() {
        let ours = CaptionFunctions::SIGNATURES.iter().map(|(name, ..)| *name);
        let mut known: Vec<_> = ours
            .chain(["bale_cc_abi_version", "bale_cc_flush", "bale_cc_push"])
            .collect();
        known.sort_unstable();
        let declared = GPU.split("extern \"C\" fn ").skip(1);
        let name = |function: &'static str| function.split_once('(').unwrap().0;
        let mut declared: Vec<_> = declared.map(name).collect();
        declared.retain(|name| name.starts_with("bale_cc_"));
        declared.sort_unstable();
        assert_eq!(known, declared);
        let packet = ["u64", "pointer", "usize", "i64", "u32", "u32"];
        compare(&[
            ("bale_cc_abi_version", &[], "u32"),
            ("bale_cc_push", &packet, "i32"),
            ("bale_cc_flush", &["u64"], "i32"),
        ]);
        for name in declared {
            assert!(PACKAGE_CHECK.contains(&format!("'{name}'")), "{name}");
        }
    }

    fn fields<'a>(source: &'a str, name: &str) -> Vec<&'a str> {
        let fields = between(source, &format!("pub struct {name} {{"), "\n}");
        let lines = fields.lines().map(str::trim);
        lines.filter(|line| line.starts_with("pub ")).collect()
    }

    #[test]
    fn what_is_read_and_written_has_the_same_fields_in_the_same_order() {
        for (ours, source, theirs) in [
            ("Look", GPU_STYLES, "TextStyle"),
            ("OverlayStats", GPU_SUBTITLES, "BaleSubStats"),
            ("CaptionStats", GPU_CAPTIONS, "BaleCcStats"),
        ] {
            assert_eq!(fields(LAYER, ours), fields(source, theirs), "{ours}");
            let is_c = |text: &str, name: &str| {
                let (before, _) = text.split_once(&format!("pub struct {name} {{")).unwrap();
                before
                    .trim_end()
                    .rsplit("\n\n")
                    .next()
                    .unwrap()
                    .contains("#[repr(C)]")
            };
            assert!(is_c(LAYER, ours) && is_c(source, theirs), "{ours}");
        }
        assert_eq!(size_of::<CaptionStats>(), 48);
        assert_eq!(size_of::<OverlayStats>(), 40);
        assert_eq!(size_of::<Look>(), 36);
    }

    #[test]
    fn the_bits_of_what_was_seen_are_the_same() {
        for (theirs, bit) in [
            ("SEEN_CC1", 0),
            ("SEEN_CC2", 1),
            ("SEEN_CC3", 2),
            ("SEEN_CC4", 3),
            ("SEEN_CC_DATA", 8),
            ("SEEN_DTVCC", 9),
        ] {
            assert!(GPU_CAPTIONS.contains(&format!("pub const {theirs}: u32 = 1 << {bit};")));
        }
        assert!(CAPTION_RULES.contains("SEEN_DATA: u32 = 1 << 8;"));
        assert!(CAPTION_RULES.contains("SEEN_708: u32 = 1 << 9;"));
        for channel in 1..=4 {
            let bit = bale_core::playback_closed_captions::seen_bit(channel);
            assert_eq!(bit, 1 << (channel - 1));
        }
    }
}
