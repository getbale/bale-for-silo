//! The ids that a request may name and the history may keep.

const LONGEST: usize = 256;

/// Whether it is a title's, a file's or an element's id, and nothing that could be an address or a token.
pub fn is_id(value: &str) -> bool {
    (1..=LONGEST).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

/// The id, or a word in its place.
pub fn identity(value: Option<&str>) -> &str {
    value.filter(|value| is_id(value)).unwrap_or("redacted")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_could_be_an_address_or_a_token_is_no_id() {
        let long = "x".repeat(LONGEST + 1);
        for value in [
            "https://example.org/?token=private",
            "a\nb",
            "token=private",
            "a/b",
            "é",
            "",
            &long,
        ] {
            assert!(!is_id(value), "{value}");
            assert_eq!(identity(Some(value)), "redacted");
        }
        assert_eq!(identity(None), "redacted");
        for value in ["movie-imdb-tt0000000", "A_b.9", &long[1..]] {
            assert_eq!(identity(Some(value)), value);
        }
    }
}
