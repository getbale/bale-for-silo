//! What choosing a trailer does (TvDetailTrailersSection.kt, YoutubeTrailerLauncher.kt).

use serde_json::{Value, json};

use super::*;

fn extra(content_id: &str, file_id: Option<&str>) -> Source {
    Source::Local {
        content_id: content_id.to_owned(),
        file_id: file_id.map(str::to_owned),
    }
}

fn video(site: &str, key: &str) -> Source {
    Source::Remote {
        site: site.to_owned(),
        key: key.to_owned(),
    }
}

#[test]
fn an_extra_plays_by_its_content_id_and_file() {
    let plays = |source: Source, content_id, file_id| {
        let wanted = TrailerLaunch::Extra {
            content_id,
            file_id,
        };
        assert_eq!(source.launch(), Some(wanted));
    };
    let padded = extra(" local-0a1b2c ", Some("91"));
    plays(padded, "local-0a1b2c", Some("91"));
    plays(extra("movie-tmdb-1", None), "movie-tmdb-1", None);
    // Still one part of a path.
    plays(extra("extra:1", None), "extra:1", None);
}

#[test]
fn an_extra_whose_id_is_none_of_the_servers_starts_nothing() {
    let ids = [
        "",
        "   ",
        "..",
        "https://example.org/extra.mp4",
        "//example.org/extra.mp4",
        "/api/v2/media/1",
        "a/../b",
        "a\\b",
        "a?b=1",
        "a#b",
        "a%2Fb",
        "a b",
    ];
    for id in ids {
        assert_eq!(extra(id, Some("1")).launch(), None, "{id}");
    }
    assert_eq!(extra(&"a".repeat(257), None).launch(), None);
}

#[test]
fn a_youtube_video_opens_its_public_page() {
    let link = |source: Source| match source.launch() {
        Some(TrailerLaunch::Link(link)) => link,
        other => panic!("{other:?}"),
    };
    const PAGE: &str = "https://www.youtube.com/watch?v=";
    let own = link(video("YouTube", "abcDEF-12_3"));
    assert_eq!(own, format!("{PAGE}abcDEF-12_3"));
    assert_eq!(link(video("youtube", " abc ")), format!("{PAGE}abc"));

    // No key leads to another host, path or fragment.
    let odd = link(video("youtube", "x&list=y/../@evil.example#z"));
    let escaped = "x%26list%3Dy%2F..%2F%40evil.example%23z";
    assert_eq!(odd, format!("{PAGE}{escaped}"));
}

#[test]
fn other_sites_and_blank_keys_start_nothing() {
    assert_eq!(video("vimeo", "123").launch(), None);
    assert_eq!(video("youtube", " ").launch(), None);
}

#[test]
fn a_page_in_csharp_reads_what_starts_a_trailer() {
    let written = |source: Source| {
        let trailer = Trailer {
            key: "k".to_owned(),
            title: "T".to_owned(),
            secondary: None,
            thumbnail_url: None,
            source,
        };
        serde_json::to_value(trailer).unwrap()["launch"].clone()
    };
    assert_eq!(
        written(extra(" a ", Some("91"))),
        json!({ "content_id": "a", "file_id": "91" })
    );
    // The app opens a link by itself.
    let link = json!({ "content_id": null, "file_id": null });
    assert_eq!(written(video("youtube", "abc")), link);
    assert_eq!(written(extra("..", None)), Value::Null);
}
