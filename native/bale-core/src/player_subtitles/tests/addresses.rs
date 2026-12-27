use super::plans::{SERVER, on_server};
use crate::pgs_schedule::range_at;
use crate::player_subtitles::address::{resolve, window};

const KEY: &str = "0123456789abcdefaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

#[test]
fn the_servers_subtitle_addresses_are_taken() {
    let external = format!(
        "/api/v2/stream/session/subtitles/0.srt?file_id=42&original=1&external_subtitle_key={KEY}"
    );
    for raw in [
        "/api/v2/stream/session/subtitles/3.ass?file_id=42",
        "/api/v2/stream/session/subtitles/3.srt?file_id=42&original=1",
        "/api/v2/stream/session/subtitles/3.vtt?file_id=42&downloaded_subtitle_id=7",
        "/api/v2/stream/session/subtitles/0.vtt?file_id=407&embedded_stream_index=3",
        &external,
        "/api/v2/stream/session/subtitles/2/fonts?file_id=42&embedded_stream_index=5",
        "/api/v2/stream/session/subtitles/3",
        "/api/v2/stream/session/subtitles/0.sup?file_id=42&embedded_stream_index=3&windowed=1&position=120.5&duration=180",
        "/api/v2/stream/session/subtitles/0.sup?position=.5&duration=3600",
    ] {
        assert_eq!(resolve(Some(raw), SERVER), Some(on_server(raw)), "{raw}");
    }
    let spaced = "  /api/v2/stream/session/subtitles/3.ass\n";
    let address = on_server("/api/v2/stream/session/subtitles/3.ass");
    assert_eq!(resolve(Some(spaced), SERVER), Some(address));
}

#[test]
fn any_other_address_is_refused() {
    let long = format!(
        "/api/v2/stream/session/subtitles/3.ass?file_id={}",
        "1".repeat(19)
    );
    let key = format!(
        "/api/v2/stream/session/subtitles/0.srt?external_subtitle_key={}",
        "a".repeat(129)
    );
    for raw in [
        "",
        " ",
        "https://silo.example.com/api/v2/stream/session/subtitles/3.ass",
        "//elsewhere.example.com/api/v2/stream/session/subtitles/3.ass",
        "/api/v2/stream/session/file.mp4",
        "/api/v2/playback/transcode/session/subtitles/3.ass",
        "/api/v2/stream/session/subtitles/3/fonts/extra",
        "/api/v2/stream/session/subtitles/3/other",
        "/api/v2/stream/session/subtitles/",
        "/api/v2/stream//subtitles/3.ass",
        "/api/v2/stream/session/subtitles/../../admin",
        "/api/v2/stream/session/subtitles/..",
        "/api/v2/stream/session/subtitles/%2e%2E",
        "/api/v2/stream/session/subtitles/a%2Fb",
        "/api/v2/stream/session/subtitles/a%5cb",
        "/api/v2/stream/session/subtitles/a\\b",
        "/api/v2/items/subtitles/3.ass",
        "/api/v2/stream/session/subtitles/3.ass?",
        "/api/v2/stream/session/subtitles/3.ass?file_id",
        "/api/v2/stream/session/subtitles/3.ass?=1",
        "/api/v2/stream/session/subtitles/3.ass?file_id=",
        "/api/v2/stream/session/subtitles/3.ass?file_id=42&file_id=43",
        "/api/v2/stream/session/subtitles/3.ass?file_id=42&",
        "/api/v2/stream/session/subtitles/3.ass?file_id=abc",
        &long,
        "/api/v2/stream/session/subtitles/0.srt?file_id=42&external_subtitle_key=../x",
        &key,
        "/api/v2/stream/session/subtitles/3.ass?original=0",
        "/api/v2/stream/session/subtitles/3.ass?redirect=1",
        "/api/v2/stream/session/subtitles/3.ass?remux_range=refuse",
        "/api/v2/stream/session/subtitles/3.ass?u=http://elsewhere.example.com",
        "/api/v2/stream/session/subtitles/3.ass#x",
        "/api/v2/stream/session/subtitles/0.sup?windowed=2",
        "/api/v2/stream/session/subtitles/0.sup?position=-1",
        "/api/v2/stream/session/subtitles/0.sup?position=+1",
        "/api/v2/stream/session/subtitles/0.sup?position=1e3",
        "/api/v2/stream/session/subtitles/0.sup?position=.",
        "/api/v2/stream/session/subtitles/0.sup?position=NaN",
        "/api/v2/stream/session/subtitles/0.sup?position=Infinity",
        "/api/v2/stream/session/subtitles/0.sup?duration=0",
        "/api/v2/stream/session/subtitles/0.sup?duration=3601",
        "/api/v2/stream/session/subtitles/0.sup?windowed=1&windowed=1",
    ] {
        assert_eq!(resolve(Some(raw), SERVER), None, "{raw}");
    }
    assert_eq!(resolve(None, SERVER), None);
}

#[test]
fn the_address_goes_to_the_server_that_plays() {
    let raw = "/api/v2/stream/session/subtitles/3.ass";
    let resolved = |server: &str| resolve(Some(raw), server);
    let below = "http://silo.example.com:8096/silo";
    assert_eq!(resolved(below), Some(format!("{below}{raw}")));
    assert_eq!(
        resolved(&format!("{below}/")),
        Some(format!("{below}{raw}"))
    );
    for server in [
        "ftp://silo.example.com",
        "https://user@silo.example.com",
        "https://silo.example.com?x=1",
        "https://silo.example.com#x",
        "https://silo.example.com/../x",
        "silo.example.com",
    ] {
        assert_eq!(resolved(server), None, "{server}");
    }
}

#[test]
fn what_an_address_cannot_hold_is_escaped() {
    let resolved = |track| {
        let raw = format!("/api/v2/stream/s/subtitles/{track}");
        let address = resolve(Some(&raw), SERVER).unwrap();
        address.rsplit_once('/').unwrap().1.to_owned()
    };
    // What .NET's Uri makes of them.
    assert_eq!(resolved("a b.srt"), "a%20b.srt");
    assert_eq!(resolved("é.srt"), "%C3%A9.srt");
    assert_eq!(resolved("%41%7e.srt"), "A~.srt");
    assert_eq!(resolved("a%zz.srt"), "a%25zz.srt");
    assert_eq!(resolved("a%"), "a%25");
    assert_eq!(resolved("x%2525%20.srt"), "x%2525%20.srt");
    assert_eq!(resolved("a\"<>^`{|}.srt"), "a%22%3C%3E%5E%60%7B%7C%7D.srt");
    assert_eq!(resolved("a:b@c!$&'()*+,;=[].srt"), "a:b@c!$&'()*+,;=[].srt");
}

#[test]
fn a_window_takes_the_place_of_the_one_in_the_address() {
    let raw =
        "/api/v2/stream/session/subtitles/3.sup?file_id=42&windowed=1&position=0&duration=180";
    let address = resolve(Some(raw), SERVER).unwrap();
    let window_at = |place| window(&address, range_at(place));
    let expected =
        "/api/v2/stream/session/subtitles/3.sup?file_id=42&windowed=1&position=1470&duration=180";
    assert_eq!(window_at(1500.0), on_server(expected));
    // The server takes it, as it took the address itself.
    assert_eq!(resolve(Some(expected), SERVER), Some(on_server(expected)));

    // Thousandths at most.
    let at = |place| window_at(place).split('&').nth(2).unwrap().to_owned();
    assert_eq!(at(0.0), "position=0");
    assert_eq!(at(31.5), "position=1.5");
    assert_eq!(at(1530.12349), "position=1500.123");
    assert_eq!(at(1530.1235), "position=1500.124");
}

#[test]
fn an_address_without_a_query_gets_the_windows() {
    let address = on_server("/api/v2/stream/session/subtitles/1.sup");
    assert_eq!(
        window(&address, range_at(0.0)),
        format!("{address}?windowed=1&position=0&duration=180")
    );
}
