//! JSON parsers for a wide card's art. Plain Rust, tested on Linux.
//!
//! `art` (the Calendar's day; a landing card without a `picture`):
//!
//! `{"kind": "cover" | "poster", "key"}`, `{"kind": "title", "logo", "background" (or none)}` or `{"kind": "none"}`; the
//! values are picture keys. `gap` (Detail's upcoming and missing episodes): [`parse_gap_art`]. `title_art` (Detail's episodes): `{"logo", "background" (or none)}`, an empty logo when title
//! art is off.

use serde_json::Value;
use ui::card_art::CardArt;

/// The art of an `art` member (absent, or of a kind not known here: nothing); `None` when a key is missing.
pub fn parse_art(art: Option<&Value>) -> Option<CardArt> {
    let key = |name: &str| art?.get(name)?.as_str().map(str::to_owned);
    Some(match key("kind").as_deref() {
        Some("cover") => CardArt::Cover(key("key")?),
        Some("poster") => CardArt::Poster(key("key")?),
        Some("title") => CardArt::Title {
            logo: Some(key("logo")?),
            background: key("background"),
        },
        _ => CardArt::None,
    })
}

/// A landing card's art: its `picture`, else its `art` member. One that can't be read is no art, so that it doesn't
/// cost the page.
pub fn parse_landing_art(picture: Option<String>, art: Option<&Value>) -> CardArt {
    match picture {
        Some(key) => CardArt::Cover(key),
        None => parse_art(art).unwrap_or_default(),
    }
}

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

    fn parse(art: Value) -> Option<CardArt> {
        parse_art(Some(&art))
    }

    #[test]
    fn reads_every_kind_and_refuses_one_without_its_key() {
        let title = |background: Option<&str>| CardArt::Title {
            logo: Some("l".into()),
            background: background.map(str::to_owned),
        };
        assert_eq!(parse_art(None), Some(CardArt::None));
        for nothing in [json!({"kind": "none"}), json!({"kind": 5}), json!(null)] {
            assert_eq!(parse(nothing), Some(CardArt::None));
        }
        let cover = json!({"kind": "cover", "key": "c"});
        assert_eq!(parse(cover), Some(CardArt::Cover("c".into())));
        let poster = json!({"kind": "poster", "key": "p"});
        assert_eq!(parse(poster), Some(CardArt::Poster("p".into())));
        let over = json!({"kind": "title", "logo": "l", "background": "b"});
        assert_eq!(parse(over), Some(title(Some("b"))));
        let alone = json!({"kind": "title", "logo": "l"});
        assert_eq!(parse(alone), Some(title(None)));
        for kind in ["cover", "poster", "title"] {
            assert_eq!(parse(json!({"kind": kind, "background": "b"})), None);
        }
    }

    #[test]
    fn a_landing_card_shows_its_picture_else_its_art_and_a_broken_one_is_no_art() {
        let parse = |art: Value| parse_landing_art(None, Some(&art));
        let poster = json!({"kind": "poster", "key": "p"});
        let cover = CardArt::Cover("c".into());
        assert_eq!(parse_landing_art(Some("c".into()), None), cover);
        assert_eq!(parse_landing_art(Some("c".into()), Some(&poster)), cover);
        assert_eq!(parse_landing_art(None, None), CardArt::None);
        assert_eq!(parse(poster), CardArt::Poster("p".into()));
        for background in [Some("b"), None] {
            assert_eq!(
                parse(json!({"kind": "title", "logo": "l", "background": background})),
                CardArt::Title {
                    logo: Some("l".into()),
                    background: background.map(str::to_owned),
                }
            );
        }
        for broken in [
            json!({"kind": "poster"}),
            json!({"kind": "title", "background": "b"}),
            json!({"kind": "poster", "key": 5}),
            json!("poster"),
            json!(null),
        ] {
            assert_eq!(parse(broken), CardArt::None);
        }
    }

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
