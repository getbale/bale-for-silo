//! What the first version of the player (C#) made of the same files and places. The two agreed on every one when they
//! were recorded.

use serde::Deserialize;

use crate::pgs_schedule::{PgsRange, plan_refresh, retry_after_ms, video_dimension};
use crate::subtitle_stage::{normalize_text_owned, parse_font_bundle};

#[derive(Deserialize)]
struct Files {
    texts: Vec<RecordedText>,
    bundles: Vec<RecordedBundle>,
}

/// Bytes as hexadecimal digits.
#[derive(Deserialize)]
struct RecordedText {
    file: String,
    text: String,
}

#[derive(Deserialize)]
struct RecordedBundle {
    bundle: String,
    /// Names with their bytes as hexadecimal digits. None: the bundle was refused.
    fonts: Option<Vec<(String, String)>>,
}

/// Seconds are here as the bits of the number, which JSON can't always hold.
#[derive(Deserialize)]
struct RecordedPlace {
    place: u64,
    film: Option<u64>,
    loaded: Option<(u64, u64)>,
    loading: Option<(u64, u64)>,
    now: i64,
    retry: i64,
    cancels: bool,
    clears: bool,
    fetches: Option<(u64, u64)>,
}

fn files() -> Files {
    let files = include_str!("../../../tests/fixtures/subtitle-files.json");
    serde_json::from_str(files).unwrap()
}

fn bytes(hex: &str) -> Vec<u8> {
    let digits = hex.as_bytes().chunks(2);
    let digits = digits.map(|pair| std::str::from_utf8(pair).unwrap());
    digits
        .map(|pair| u8::from_str_radix(pair, 16).unwrap())
        .collect()
}

#[test]
fn a_text_comes_out_as_in_the_first_version() {
    let texts = files().texts;
    assert_eq!(texts.len(), 140);
    for RecordedText { file, text } in texts {
        let (buffer, start) = normalize_text_owned(bytes(&file));
        assert_eq!(buffer[start..], bytes(&text), "{file}");
    }
}

#[test]
fn a_font_bundle_is_read_as_in_the_first_version() {
    let bundles = files().bundles;
    let refused = bundles.iter().filter(|it| it.fonts.is_none()).count();
    assert!(refused > 0 && bundles.len() > 40);
    for RecordedBundle { bundle, fonts } in bundles {
        let read = parse_font_bundle(bundle.as_bytes()).ok();
        let read = read.map(|fonts| fonts.into_iter().map(|it| (it.name, it.data)));
        let fonts = fonts.map(|it| it.into_iter().map(|(name, data)| (name, bytes(&data))));
        assert_eq!(
            read.map(Vec::from_iter),
            fonts.map(Vec::from_iter),
            "{bundle}"
        );
    }
}

#[test]
fn a_window_is_fetched_where_the_first_version_fetched_one() {
    let places = include_str!("../../../tests/fixtures/picture-windows.json");
    let places: Vec<RecordedPlace> = serde_json::from_str(places).unwrap();
    assert_eq!(places.len(), 300);
    let range = |bits: Option<(u64, u64)>| {
        bits.map(|(start, end)| PgsRange {
            start: f64::from_bits(start),
            end: f64::from_bits(end),
        })
    };
    for (number, it) in places.into_iter().enumerate() {
        let plan = plan_refresh(
            f64::from_bits(it.place),
            it.film.map(f64::from_bits),
            range(it.loaded),
            range(it.loading),
            it.now,
            it.retry,
        );
        assert_eq!(plan.cancel_loading, it.cancels, "place {number}");
        assert_eq!(plan.clear_loaded, it.clears, "place {number}");
        let fetched = plan.start_fetch.then_some(plan.fetch_range);
        let fetched = fetched.map(|it| (it.start.to_bits(), it.end.to_bits()));
        assert_eq!(fetched, it.fetches, "place {number}");
    }
}

#[test]
fn numbers_at_their_limits_are_taken_as_in_the_first_version() {
    let sizes = [
        (None, 0),
        (Some(i64::MIN), 0),
        (Some(-1), 0),
        (Some(0), 0),
        (Some(1), 1),
        (Some(3840), 3840),
        (Some(16_384), 16_384),
        (Some(16_385), 0),
        (Some(i64::MAX), 0),
    ];
    for (size, taken) in sizes {
        assert_eq!(video_dimension(size), taken, "{size:?}");
    }
    assert_eq!(retry_after_ms(0), 10_000);
    assert_eq!(retry_after_ms(i64::MAX - 10_000), i64::MAX);
    assert_eq!(retry_after_ms(i64::MAX), i64::MIN + 9_999);
}
