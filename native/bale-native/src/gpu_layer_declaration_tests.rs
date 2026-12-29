//! The layer's declarations against native/bale-gpu's own.

use super::super::{CAPTIONS_ABI, SUBTITLES_ABI};
use super::*;

const GPU: &str = include_str!("../../bale-gpu/src/lib.rs");
const GPU_SUBTITLES: &str = include_str!("../../bale-gpu/src/subs/mod.rs");
const GPU_CAPTIONS: &str = include_str!("../../bale-gpu/src/subs/cc/mod.rs");
const GPU_STYLES: &str = include_str!("../../bale-gpu/src/subs/convert/ass_writer.rs");
const LAYER: &str = include_str!("../../bale-core/src/player_subtitles/layer.rs");
const CAPTION_RULES: &str = include_str!("../../bale-core/src/player_subtitles/captions.rs");
const PACKAGE_CHECK: &str = include_str!("../../bale-xbox/package/gpu_exports.py");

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
        assert!(PACKAGE_CHECK.contains(&format!("\"{name}\"")), "{name}");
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
