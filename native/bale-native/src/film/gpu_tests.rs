//! The film's declarations against native/bale-gpu's own.

use super::*;

const GPU: &str = include_str!("../../../bale-gpu/src/lib.rs");
const LIFECYCLE: &str = include_str!("../../../bale-gpu/src/lifecycle.rs");
#[cfg(feature = "debug-probes")]
const OBSERVER: &str = include_str!("../../../bale-gpu/src/frames.rs");
const SESSION: &str = include_str!("../../../bale-gpu/src/engine_session.rs");
const EVENTS: &str = include_str!("../../../bale-gpu/src/engine_events.rs");
const WATCH: &str = include_str!("../../../bale-core/src/film_order/watch.rs");
const OURS: &str = include_str!("gpu.rs");

/// What `declared` holds up to the bracket that ends it, split at the commas outside of any other bracket.
fn arguments(declared: &str) -> (Vec<&str>, &str) {
    let (mut depth, mut start, mut all) = (0, 0, Vec::new());
    for (at, letter) in declared.char_indices() {
        match letter {
            ')' if depth == 0 => {
                all.push(&declared[start..at]);
                all.retain(|argument| !argument.trim().is_empty());
                return (all, &declared[at + 1..]);
            }
            ',' if depth == 0 => {
                all.push(&declared[start..at]);
                start = at + 1;
            }
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
    }
    panic!("no end: {declared}");
}

/// A type as the C ABI sees it.
fn kind(rust: &str) -> &str {
    match rust.trim() {
        pointer if pointer.starts_with('*') || pointer == "Pointer" => "pointer",
        "HMODULE" => "pointer",
        callback if callback.starts_with("Option<") => "callback",
        number => number,
    }
}

pub fn compare(source: &str, functions: &[(&str, &[&str], &str)]) {
    for (name, takes, answers) in functions {
        let start = format!("extern \"C\" fn {name}(");
        let (_, declared) = source
            .split_once(&start)
            .unwrap_or_else(|| panic!("{name}"));
        let (declared, rest) = arguments(declared);
        let argument = |argument: &&str| kind(argument.split_once(':').unwrap().1).to_owned();
        let declared: Vec<_> = declared.iter().map(argument).collect();
        let takes: Vec<_> = takes.iter().map(|argument| kind(argument)).collect();
        assert_eq!(takes, declared, "{name}");
        let answer = rest.split_once('{').unwrap().0;
        assert_eq!(*answers, answer.trim().trim_start_matches("-> "), "{name}");
    }
}

#[test]
fn the_functions_are_those_of_bale_gpu() {
    compare(GPU, EngineFunctions::SIGNATURES);
    compare(LIFECYCLE, DeviceFunctions::SIGNATURES);
    assert!(GPU.contains(&format!("const ABI_VERSION: u32 = {ENGINE_ABI};")));
    let version = "fn bale_gpu_lifecycle_abi_version() -> u32 {\n    ";
    assert!(LIFECYCLE.contains(&format!("{version}{LIFECYCLE_ABI}\n")));
}

#[cfg(feature = "debug-probes")]
#[test]
fn the_debug_functions_are_those_of_bale_gpu() {
    let of_observer =
        |function: &&(&str, &[&str], &str)| function.0.starts_with("bale_frame_observer");
    let all = EngineProbes::SIGNATURES.iter();
    let (observer, session): (Vec<_>, Vec<_>) = all.partition(of_observer);
    compare(OBSERVER, &observer.into_iter().copied().collect::<Vec<_>>());
    compare(GPU, &session.into_iter().copied().collect::<Vec<_>>());
}

/// The fields of a type that both sides read. Without `repr(C)` the compiler puts them in an order of its own.
pub fn fields<'a>(source: &'a str, name: &str) -> Vec<&'a str> {
    let (before, rest) = source
        .split_once(&format!("pub struct {name} {{"))
        .unwrap_or_else(|| panic!("{name}"));
    let attributes = before.rsplit("\n\n").next().unwrap();
    assert!(attributes.contains("#[repr(C)]"), "{name}");
    let lines = rest.split_once("\n}").unwrap().0.lines().map(str::trim);
    lines.filter(|line| line.starts_with("pub ")).collect()
}

#[test]
fn what_is_read_has_the_same_fields_in_the_same_order() {
    let types = |fields: Vec<&str>| -> Vec<String> {
        let kind = |field: &&str| field.split_once(": ").unwrap().1.to_owned();
        fields.iter().map(kind).collect()
    };
    for (source, ours, theirs, name) in [
        (OURS, "EngineStream", SESSION, "StreamInfo"),
        (WATCH, "EngineState", SESSION, "SessionState"),
        (WATCH, "EngineEvent", EVENTS, "PlaybackEvent"),
    ] {
        let theirs = types(fields(theirs, name));
        assert_eq!(types(fields(source, ours)), theirs, "{ours}");
    }
    assert_eq!(size_of::<EngineStream>(), 348);
}

#[cfg(feature = "debug-probes")]
#[test]
fn a_frames_record_has_the_same_fields_in_the_same_order() {
    const FRAMES: &str = include_str!("../../../bale-core/src/frames.rs");
    let named = |source| -> Vec<String> {
        let fields = fields(source, "FrameRecord").into_iter();
        fields
            .map(|field| field.replace("now_milliseconds", "now_ms"))
            .collect()
    };
    assert_eq!(named(FRAMES), named(OBSERVER));
    assert_eq!(size_of::<FrameRecord>(), 40);
}
