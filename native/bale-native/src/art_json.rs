//! JSON parsers for the art of Detail's episodes. Plain Rust, tested on Linux.
//!
//! `gap` (upcoming and missing episodes): [`parse_gap_art`]. `title_art`: `{"logo", "background" (or none)}`, an empty
//! logo when title art is off.

use serde_json::Value;
use ui::card_art::CardArt;

/// The art of a `title_art` member; nothing when it is absent or has no logo member.
pub fn parse_title_art(art: Option<&Value>) -> CardArt {
    let key = |name: &str| art?.get(name)?.as_str().map(str::to_owned);
    match key("logo") {
        Some(logo) => CardArt::Title {
            logo: Some(logo).filter(|logo| !logo.is_empty()),
            background: key("background"),
        },
        None => CardArt::None,
    }
}

/// The art under the words of a `gap` member: `{"still"}` or `{"background"}`, gray when it is `"missing"`.
pub fn parse_gap_art(gap: &Value) -> CardArt {
    let key = |name: &str| gap.get(name)?.as_str().map(str::to_owned);
    let still = key("still");
    let is_still = still.is_some();
    match still.or_else(|| key("background")) {
        Some(key) => CardArt::Gap {
            key,
            is_still,
            is_gray: gap.get("missing") == Some(&Value::Bool(true)),
        },
        None => CardArt::None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_gap_shows_its_still_else_its_series_art() {
        let gap = |key: &str, is_still, is_gray| CardArt::Gap {
            key: key.into(),
            is_still,
            is_gray,
        };
        assert_eq!(parse_gap_art(&json!({"still": "s"})), gap("s", true, false));
        let missing = json!({"background": "b", "missing": true});
        assert_eq!(parse_gap_art(&missing), gap("b", false, true));
        assert_eq!(parse_gap_art(&json!({"heading": "Today"})), CardArt::None);
    }

    #[test]
    fn an_empty_logo_of_an_episode_is_its_background_alone() {
        let parse = |art: Value| parse_title_art(Some(&art));
        let title = |logo: Option<&str>, background: Option<&str>| CardArt::Title {
            logo: logo.map(str::to_owned),
            background: background.map(str::to_owned),
        };
        let both = json!({"logo": "l", "background": "b"});
        assert_eq!(parse(both), title(Some("l"), Some("b")));
        assert_eq!(parse(json!({"logo": "l"})), title(Some("l"), None));
        let off = json!({"logo": "", "background": "b"});
        assert_eq!(parse(off), title(None, Some("b")));
        assert_eq!(parse(json!({"background": "b"})), CardArt::None);
        assert_eq!(parse_title_art(None), CardArt::None);
    }
}
