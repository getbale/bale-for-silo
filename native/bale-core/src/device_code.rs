//! `DeviceCodeFormat`: how device sign-in codes and the verification address are shown.

use serde::Deserialize;

use crate::dotnet::{
    char_to_upper_invariant, is_blank, is_letter_or_digit, starts_with_ignore_case,
};

/// Eight digits ("4821-7730"), or eight letters and digits from older servers; shown grouped 4+4.
const LENGTH: usize = 8;

const HTTPS: &str = "https://";

#[derive(Deserialize)]
pub struct ActivateArgs {
    pub uri: Option<String>,
    pub complete: String,
}

/// Strips everything but letters and digits and uppercases, the form the server compares.
pub fn normalize(input: &str) -> String {
    input
        .chars()
        .filter(|&c| is_letter_or_digit(c))
        .map(char_to_upper_invariant)
        .collect()
}

/// "4821-7730" → "4821 7730". Anything that isn't eight characters is shown as sent, dashes as spaces.
pub fn display(user_code: &str) -> String {
    // Every letter or digit kept is one UTF-16 unit, so characters count as .NET's Length does.
    let compact: Vec<char> = normalize(user_code).chars().collect();
    if compact.len() != LENGTH {
        return user_code.trim().replace('-', " ");
    }
    let (first, second) = compact.split_at(LENGTH / 2);
    first.iter().chain(&[' ']).chain(second).collect()
}

/// The typed-URL form of the verification address: "silo.example.com/activate", without the https scheme
/// (http keeps it, since the browser needs it).
pub fn activate_text(uri: Option<&str>, complete: &str) -> String {
    let raw = match uri {
        Some(uri) if !is_blank(Some(uri)) => uri,
        _ => complete.split('?').next().unwrap_or_default(),
    };
    let trimmed = raw.trim().trim_end_matches('/');
    if starts_with_ignore_case(trimmed, HTTPS) {
        trimmed.chars().skip(HTTPS.len()).collect()
    } else {
        trimmed.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_group_only_when_eight_long() {
        assert_eq!(display("4821-7730"), "4821 7730");
        assert_eq!(display(" ab-cd ef gh "), "ABCD EFGH");
        assert_eq!(display(" ab-cd "), "ab cd");
        assert_eq!(display("😀1234567"), "😀1234567");
        assert_eq!(normalize("ſ-ß 𐐨é"), "SßÉ");
    }

    #[test]
    fn only_https_is_dropped() {
        assert_eq!(activate_text(Some("HTTPS://a.b/x//"), ""), "a.b/x");
        assert_eq!(activate_text(Some("http://a.b/"), ""), "http://a.b");
        assert_eq!(activate_text(Some("httpſ://a.b"), ""), "httpſ://a.b");
        assert_eq!(activate_text(Some(" "), "https://a.b/x?code=1?2"), "a.b/x");
        assert_eq!(activate_text(None, ""), "");
    }
}
