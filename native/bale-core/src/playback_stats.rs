//! Ported from `PlaybackStats` and `PlaybackOptionsInfo` (src/Bale.Core/Playback): the Options panel's Stats and Info
//! text and the debug overlay's rows. The Stats tab is Apple's tvOS panel (PlaybackStatsPanel.swift,
//! PlaybackStats.swift), with Apple's English labels and value formats.

pub mod labels;
pub mod options_facts;
pub mod plan_facts;
pub mod rows;

/// The longest plan id or codec that is shown or logged.
const MAX_ID_LENGTH: usize = 160;

/// A plan's id or codec, trimmed, or `None` for anything else. Plan fields are protocol ids, not free-form server
/// diagnostics: unexpected values are rejected rather than redacted, so neither the screen, debug `where` nor the log can
/// disclose request data.
pub fn metadata_id(value: Option<&str>) -> Option<&str> {
    let value = value?.trim();
    let allowed =
        |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b'+' | b' ');
    ((1..=MAX_ID_LENGTH).contains(&value.len()) && value.bytes().all(allowed)).then_some(value)
}

/// [`metadata_id`] of each value in order, for a log line's one call.
pub fn metadata_ids(values: &[Option<String>]) -> Vec<Option<String>> {
    let ids = values
        .iter()
        .map(|value| metadata_id(value.as_deref()).map(str::to_owned));
    ids.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_short_ascii_ids_pass() {
        assert_eq!(metadata_id(Some("\u{a0} Main 10+ \n")), Some("Main 10+"));
        let longest = "a".repeat(160);
        assert_eq!(metadata_id(Some(&longest)), Some(longest.as_str()));
        assert_eq!(metadata_id(Some(&"a".repeat(161))), None);
        for rejected in [
            "",
            " ",
            "a=b",
            "a/b",
            "a:b",
            "two\nlines",
            "café",
            "٣",
            "a\u{a0}b",
            "\u{212a}",
        ] {
            assert_eq!(metadata_id(Some(rejected)), None, "{rejected:?}");
        }
        assert_eq!(metadata_id(None), None);
    }
}
