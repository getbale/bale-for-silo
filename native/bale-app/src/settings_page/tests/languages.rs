//! The languages to choose from, and their names. The names are those that .NET gives them, as the page in C# showed them.

use super::super::languages::{choices, is_language, name};

const NAMES: [(&str, &str); 46] = [
    ("ar", "Arabic"),
    ("bn", "Bangla"),
    ("bg", "Bulgarian"),
    ("zh", "Chinese"),
    ("zh-Hans", "Chinese (Simplified)"),
    ("zh-Hant", "Chinese (Traditional)"),
    ("hr", "Croatian"),
    ("cs", "Czech"),
    ("da", "Danish"),
    ("nl", "Dutch"),
    ("en", "English"),
    ("en-US", "English (United States)"),
    ("en-GB", "English (United Kingdom)"),
    ("fi", "Finnish"),
    ("fr", "French"),
    ("fr-CA", "French (Canada)"),
    ("de", "German"),
    ("el", "Greek"),
    ("he", "Hebrew"),
    ("hi", "Hindi"),
    ("hu", "Hungarian"),
    ("id", "Indonesian"),
    ("it", "Italian"),
    ("ja", "Japanese"),
    ("ko", "Korean"),
    ("ms", "Malay"),
    ("no", "Norwegian"),
    ("fa", "Persian"),
    ("pl", "Polish"),
    ("pt", "Portuguese"),
    ("pt-BR", "Portuguese (Brazil)"),
    ("pt-PT", "Portuguese (Portugal)"),
    ("ro", "Romanian"),
    ("ru", "Russian"),
    ("sk", "Slovak"),
    ("sl", "Slovenian"),
    ("es", "Spanish"),
    ("es-419", "Spanish (Latin America)"),
    ("es-ES", "Spanish (Spain)"),
    ("sv", "Swedish"),
    ("ta", "Tamil"),
    ("te", "Telugu"),
    ("th", "Thai"),
    ("tr", "Turkish"),
    ("uk", "Ukrainian"),
    ("vi", "Vietnamese"),
];

fn strings(tags: &[&str]) -> Vec<String> {
    tags.iter().map(|tag| (*tag).to_owned()).collect()
}

#[test]
fn the_manifests_languages_and_their_names() {
    let tags = choices("", &[]);
    assert_eq!(tags, NAMES.map(|(tag, _)| tag));
    for (tag, label) in NAMES {
        assert_eq!(name(tag), label, "{tag}");
    }
}

#[test]
fn other_tags_and_their_names() {
    for (tag, label) in [
        ("eng", "English"),
        ("de_AT", "German (Austria)"),
        ("sr-Latn-RS", "Serbian (Latin, Serbia)"),
        ("nb", "Norwegian Bokmål"),
        ("zh-Hant-TW", "Chinese (Traditional, Taiwan)"),
        ("xx", "XX"),
    ] {
        assert_eq!(name(tag), label);
    }
}

#[test]
fn each_language_is_there_once_and_the_set_one_as_it_is_spelled() {
    let suggested = strings(&[
        "ja",
        "x-klingon",
        "Off",
        "de-AT",
        "de_AT",
        "pt_BR",
        "und",
        " ",
    ]);
    let tags = choices("eng", &suggested);
    let mut expected = strings(&NAMES.map(|(tag, _)| tag));
    expected[10] = "eng".to_owned();
    expected.push("de-AT".to_owned());
    assert_eq!(tags, expected);
    assert_eq!(choices("gsw", &[]).last().unwrap(), "gsw");
}

#[test]
fn what_clients_stored_for_none_is_no_language() {
    for tag in ["en", "es-419", "zh_Hant"] {
        assert!(is_language(tag), "{tag}");
    }
    for tag in [
        "",
        "Default",
        "Off",
        "English",
        "und",
        "e",
        "x-silo-original",
    ] {
        assert!(!is_language(tag), "{tag}");
    }
}
