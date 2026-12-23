//! What the comparison with C# (TitleFeedTests.cs) does not see: the files' own text, and that every kind of page knows
//! its own questions only.

use std::sync::Arc;

use crate::catalog::Page;
use crate::catalog::title::Title;

fn page(answer: &str) -> Page {
    Page::Title(Arc::new(
        Title::read(answer.as_bytes(), "https://s").unwrap(),
    ))
}

fn files(answer: &str) -> String {
    let files = page(answer).call("playback", b"null").unwrap();
    String::from_utf8(files).unwrap()
}

#[test]
fn the_files_stay_the_servers_own_words() {
    let versions = r#"[ {"file_id": "1", "duration": 1.50, "new": {"a": [1e2]}}, 7 ]"#;
    let answer = format!(r#"{{"title": "t", "versions": {versions}, "type": "movie"}}"#);
    let expected = format!(r#"{{"versions":{versions},"playback_variants":null}}"#);
    assert_eq!(files(&answer), expected);
    for none in ["{}", "null", "[]", ""] {
        assert_eq!(files(none), r#"{"versions":null,"playback_variants":null}"#);
    }
}

#[test]
fn a_file_loses_only_the_value_nothing_can_read() {
    let answer = r#"{"versions": [{"file_id": "1", "file_name": "half \ud83d"}], "playback_variants": [1e999]}"#;
    let expected =
        r#"{"versions":[{"file_id": "1", "file_name": null}],"playback_variants":[null]}"#;
    assert_eq!(files(answer), expected);
}

#[test]
fn a_title_is_no_landing() {
    let title = page("{}");
    let landing = Page::of_rows(Vec::new());
    assert!(title.call("rows", b"null").is_err());
    assert!(landing.call("playback", b"null").is_err());

    let restore = |page: &Page, other| page.edit(Some(other), "restore", br#"{"content_id":"x"}"#);
    assert!(restore(&landing, &landing).is_ok());
    assert!(restore(&landing, &title).is_err());
    assert!(restore(&title, &landing).is_err());
}
