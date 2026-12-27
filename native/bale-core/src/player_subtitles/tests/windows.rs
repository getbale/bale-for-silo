use super::page::*;
use crate::player_subtitles::drawn::Drawn;
use crate::player_subtitles::play::FetchError;

fn give(page: &Page, lengths: &[usize]) {
    let mut windows = page.play.windows.lock().unwrap();
    windows.extend(lengths.iter().map(|length| window(*length)));
}

fn pictures() -> Drawn {
    Drawn::Pictures("one.sup".into())
}

/// A page that shows the pictures around second 1500 of its film.
fn showing() -> Page {
    let mut page = Page::new();
    page.moment.position = 1500.0;
    give(&page, &[1]);
    page.start(pictures());
    page.settle();
    page.forget();
    page
}

#[test]
fn a_window_is_fetched_decoded_and_shown_at_the_films_clock() {
    let mut page = Page::new();
    page.moment.position = 1500.0;
    page.moment.is_playing = true;
    give(&page, &[7]);
    page.start(pictures());
    page.settle();
    page.expect(&[
        "overlay 1920x1080",
        "cover 0 by 0 in 0",
        "bind 1",
        "bind 0",
        "bind 1",
        "clock 1500000 x1 plays",
        "fetch one.sup 1470-1650",
        "decode 7 to 1650000 for 1920x1080",
        "show 7 under 1 at 1500000",
        "layout 0,0 1920x1080",
        "clock 1500000 x1 plays",
        "- subtitles mode=render format=sup windowed=1",
    ]);
}

#[test]
fn a_place_that_is_covered_fetches_nothing() {
    let mut page = showing();
    for place in [1530.0, 1492.0] {
        page.seek(place);
        assert_eq!(page.waiting_jobs(), 0);
    }
    page.expect(&["clock 1530000 x1 stands", "clock 1492000 x1 stands"]);
}

#[test]
fn the_next_window_comes_before_the_last_one_ends_and_replaces_it_whole() {
    let mut page = showing();
    give(&page, &[2]);
    page.seek(1605.0);
    // One fetch, however often the place is told.
    page.tick(1000);
    page.settle();
    page.expect(&[
        "clock 1605000 x1 stands",
        "fetch one.sup 1575-1755",
        "decode 2 to 1755000 for 1920x1080",
        "show 2 under 1 at 1605000",
        "layout 0,0 1920x1080",
        "clock 1605000 x1 stands",
        "- subtitles mode=render format=sup windowed=1",
    ]);
}

#[test]
fn the_last_window_of_the_film_has_no_next_one() {
    let mut page = showing();
    give(&page, &[2]);
    page.seek(3500.0);
    page.settle();
    page.forget();
    page.seek(3590.0);
    assert_eq!(page.waiting_jobs(), 0);
}

#[test]
fn a_seek_out_of_the_window_takes_its_pictures_off_even_while_paused() {
    let mut page = showing();
    give(&page, &[2]);
    page.seek(1800.0);
    page.expect(&["bind 0", "bind 1", "clock 1800000 x1 stands"]);
    page.settle();
    let lines = page.diary.read();
    assert_eq!(lines[0], "fetch one.sup 1770-1950");
    assert_eq!(lines[2], "show 2 under 1 at 1800000");
}

#[test]
fn a_window_that_a_seek_overtook_is_not_shown() {
    let mut page = Page::new();
    page.moment.position = 1500.0;
    give(&page, &[1, 2]);
    page.start(pictures());
    page.work();
    page.step();
    // The first window is being decoded.
    page.seek(1800.0);
    page.forget();
    page.settle();
    let lines = page.diary.read();
    let shown = lines.iter().filter(|line| line.starts_with("show"));
    assert_eq!(shown.collect::<Vec<_>>(), ["show 2 under 1 at 1800000"]);
}

#[test]
fn a_seek_back_into_the_window_ends_the_fetch_of_the_next_one() {
    let mut page = showing();
    page.seek(1605.0);
    page.seek(1492.0);
    page.forget();
    page.settle();
    page.expect(&["fetch one.sup 1575-1755", "cancelled"]);
    // And while it was being decoded.
    give(&page, &[2]);
    page.seek(1605.0);
    page.work();
    page.step();
    page.seek(1492.0);
    page.forget();
    page.settle();
    page.expect(&["decode 2 to 1755000 for 1920x1080"]);
    page.seek(1530.0);
    assert_eq!(page.waiting_jobs(), 0, "the old window still covers it");
}

#[test]
fn a_window_that_waits_for_its_turn_is_forgotten_with_its_place() {
    let mut page = showing();
    give(&page, &[2, 3, 4]);
    page.seek(1605.0);
    page.work();
    page.step();
    // The second window is being decoded; the third is fetched and waits.
    page.seek(2000.0);
    let decode = page.waiting_jobs();
    assert_eq!(decode, 2);
    page.seek(2500.0);
    page.settle();
    let lines = page.diary.read();
    let shown = lines.iter().filter(|line| line.starts_with("show"));
    assert_eq!(shown.count(), 1);
}

#[test]
fn clearing_ends_the_fetch_and_the_next_mount_has_a_fresh_token() {
    let mut page = Page::new();
    page.start(pictures());
    page.remount(pictures());
    page.forget();
    page.work();
    page.step();
    page.expect(&["fetch one.sup 0-180", "cancelled"]);
    give(&page, &[1]);
    page.settle();
    let shown = "show 1 under 2 at 10000".to_owned();
    assert!(page.diary.read().contains(&shown));
}

#[test]
fn a_window_that_does_not_come_is_asked_for_again_after_ten_seconds() {
    let failures = [
        (
            FetchError::FAILED,
            "- subtitles failed stage=pgs_fetch hr=0x80131500",
        ),
        (
            FetchError::ENDED,
            "- subtitles failed stage=pgs_fetch hr=0x8013153B",
        ),
    ];
    for (error, line) in failures {
        let mut page = Page::new();
        page.play.windows.lock().unwrap().push_back(Err(error));
        page.start(pictures());
        page.forget();
        page.settle();
        page.expect(&["fetch one.sup 0-180", line]);
        page.tick(9900);
        assert_eq!(page.waiting_jobs(), 0);
        page.tick(100);
        assert_eq!(page.waiting_jobs(), 1);
    }
}

#[test]
fn so_is_one_that_cannot_be_decoded_or_shown() {
    for (call, line) in [
        ("decode", "- subtitles failed stage=pgs_fetch hr=0x80131501"),
        ("show", "- subtitles failed stage=pgs_bind hr=0x80070490"),
    ] {
        let mut page = Page::new();
        page.diary.answer(call, 0x8007_0490_u32 as i32);
        give(&page, &[1]);
        page.start(pictures());
        page.settle();
        assert_eq!(page.diary.read().last().map(String::as_str), Some(line));
        page.tick(9900);
        assert_eq!(page.waiting_jobs(), 0);
        page.tick(100);
        assert_eq!(page.waiting_jobs(), 1);
    }
}

#[test]
fn a_layer_that_cannot_show_pictures_is_a_failure_of_a_track_in_the_film_only() {
    for (call, stage) in [("overlay", "pgs_overlay"), ("bind", "pgs_bind")] {
        for is_embedded in [true, false] {
            let mut page = Page::new();
            page.diary.answer(call, -1);
            page.play.is_served(pictures(), true);
            page.play.plan.lock().unwrap().as_mut().unwrap().is_embedded = is_embedded;
            page.subtitles.start(page.start_of(), &page.moment);
            page.forget();
            assert_eq!(page.subtitles.opened(1, false), is_embedded);
            let line = format!("- embedded subtitle unavailable stage={stage}; replanning");
            let lines = page.diary.read();
            assert_eq!(lines, if is_embedded { vec![line] } else { vec![] });
        }
    }
}

#[test]
fn a_film_that_failed_fetches_no_more_windows() {
    let mut page = showing();
    page.moment.mount = 0;
    page.seek(1800.0);
    assert_eq!(page.waiting_jobs(), 0);
    page.expect(&["clock 1800000 x1 stands"]);
}
