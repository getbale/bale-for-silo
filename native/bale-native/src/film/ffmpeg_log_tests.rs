//! FFmpeg names the film's address in some of its lines, so nothing of it may open before Bale says where they go. That part runs on
//! Windows only: its source is read here.

const LOG: &str = include_str!("ffmpeg_log.rs");
const FILMS: &str = include_str!("../player/films.rs");
const SERVER: &str = include_str!("../debug_server/mod.rs");

fn in_order(text: &str, first: &str, then: &str) -> bool {
    let first = text.find(first).expect("the first is there");
    first < text.find(then).expect("the second is there")
}

#[test]
fn the_lines_have_their_place_before_a_film_or_the_debug_server_begins() {
    let opens = FILMS.split_once("fn open_film").unwrap().1;
    assert!(in_order(opens, "ffmpeg_log::begin()", "Ask::ShowPicture"));
    let starts = SERVER.split_once("pub fn start(").unwrap().1;
    assert!(in_order(starts, "ffmpeg_log::begin()", "listener::start("));
}

#[test]
fn a_viewers_build_has_none_of_them() {
    let release = LOG
        .split_once("#[cfg(not(feature = \"debug-probes\"))]")
        .unwrap()
        .1;
    let release = release.split_once("#[cfg(").unwrap().0;
    assert!(release.contains("SetLogProvider(None::<&ILogProvider>)"));
}
