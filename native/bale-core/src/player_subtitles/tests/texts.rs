use std::sync::Arc;

use super::page::*;
use crate::player_subtitles::Moment;
use crate::player_subtitles::drawn::{Drawn, TextFile};
use crate::player_subtitles::play::FetchError;
use crate::subtitle_stage::{StageError, StageStatus};

fn text(name: &str) -> Drawn {
    Drawn::Text(text_file(name))
}

fn give(page: &Page, text: &str, fonts: &[&str]) {
    (page.play.texts.lock().unwrap()).push_back(fetched(text, fonts));
}

/// A page whose film shows the text `one`.
fn showing() -> Page {
    let mut page = Page::new();
    give(&page, "one", &["Font"]);
    page.start(text("one.ass"));
    page.settle();
    page.forget();
    page
}

#[test]
fn a_text_comes_up_with_its_fonts_at_the_films_clock() {
    let mut page = Page::new();
    give(&page, "script", &["First", "Second"]);
    page.moment.position = 95.5;
    page.start(Drawn::Text(TextFile {
        mode: "convert",
        origin: 1.5,
        ..text_file("one.ass")
    }));
    page.settle();
    page.expect(&[
        "fetch one.ass",
        "overlay 1920x1080",
        "cover 0 by 0 in 0",
        // Fonts count for the texts that come after them.
        "font First 5",
        "font Second 6",
        "load 0 script in Arial",
        "layout 0,0 1920x1080",
        "clock 94000 x1 stands",
        "- subtitles mode=convert format=ass fonts=2 bytes=6",
    ]);
}

#[test]
fn another_mount_draws_the_same_file_without_fetching_it_again() {
    let mut page = showing();
    page.remount(text("one.ass"));
    page.settle();
    page.expect(&[
        "bind 0",
        "clear",
        // The overlay still has the fonts.
        "load 0 one in Arial",
        "layout 0,0 1920x1080",
        "clock 10000 x1 stands",
        "- subtitles mode=render format=ass fonts=1 bytes=3",
    ]);
}

#[test]
fn a_new_overlay_needs_the_fonts_again() {
    let mut page = showing();
    page.subtitles.close_mount();
    page.subtitles.drop_layer(true);
    page.remount(text("one.ass"));
    page.settle();
    let lines = page.diary.read();
    assert!(!lines.iter().any(|line| line.starts_with("fetch")));
    let first = lines.iter().position(|line| line == "font Font 4").unwrap();
    assert_eq!(lines[first + 1], "load 0 one in Arial");
}

#[test]
fn a_layer_that_went_for_good_took_the_file_along() {
    let mut page = showing();
    page.subtitles.drop_layer(false);
    give(&page, "one", &[]);
    page.remount(text("one.ass"));
    page.settle();
    assert!(page.diary.read().contains(&"fetch one.ass".to_owned()));
}

#[test]
fn any_other_subtitle_ends_what_was_kept_of_a_file() {
    for between in [
        Drawn::Nothing,
        Drawn::InFile(2),
        Drawn::Pictures("one.sup".into()),
        Drawn::Unplayable("delivery"),
    ] {
        let mut page = showing();
        page.play.windows.lock().unwrap().push_back(window(1));
        page.remount(between);
        page.settle();
        give(&page, "one", &[]);
        page.remount(text("one.ass"));
        page.settle();
        assert!(page.diary.read().contains(&"fetch one.ass".to_owned()));
    }
}

#[test]
fn another_file_is_fetched_and_its_fonts_added() {
    let mut page = showing();
    give(&page, "two", &["Other"]);
    page.remount(text("two.ass"));
    page.settle();
    page.expect(&[
        "bind 0",
        "clear",
        "fetch two.ass",
        "font Other 5",
        "load 0 two in Arial",
        "layout 0,0 1920x1080",
        "clock 10000 x1 stands",
        "- subtitles mode=render format=ass fonts=1 bytes=3",
    ]);
}

#[test]
fn a_text_waits_for_the_style_that_the_server_knows() {
    let mut page = Page::new();
    page.is_style_read = false;
    give(&page, "one", &[]);
    page.start(text("one.ass"));
    page.settle();
    page.tick(2999);
    page.expect(&["fetch one.ass"]);
    page.subtitles.set_style(style("Verdana"), &page.moment);
    page.work();
    page.expect(&[
        "overlay 1920x1080",
        "cover 0 by 0 in 0",
        "load 0 one in Verdana",
    ]);
}

#[test]
fn after_three_seconds_it_comes_up_in_the_last_style_known() {
    let mut page = Page::new();
    page.is_style_read = false;
    give(&page, "one", &[]);
    page.start(text("one.ass"));
    // Counted from when the file is here.
    page.tick(8000);
    page.settle();
    page.tick(2900);
    assert_eq!(page.waiting_jobs(), 0);
    page.tick(100);
    page.work();
    assert!(
        page.diary
            .read()
            .contains(&"load 0 one in Arial".to_owned())
    );
}

/// The jobs that the page's next ten seconds bring, tick by tick.
#[track_caller]
fn assert_asks_again(page: &mut Page) {
    page.tick(9900);
    assert_eq!(page.waiting_jobs(), 0);
    page.tick(100);
    assert_eq!(page.waiting_jobs(), 1);
}

#[track_caller]
fn assert_never_asks_again(page: &mut Page) {
    for _ in 0..4 {
        page.tick(10_000);
        page.step();
        assert_eq!(page.waiting_jobs(), 0);
    }
}

#[test]
fn a_file_that_does_not_come_is_asked_for_once_more_after_ten_seconds() {
    let mut page = Page::new();
    (page.play.texts.lock().unwrap()).push_back(Err(FetchError::FAILED));
    page.start(text("one.ass"));
    page.settle();
    page.forget();
    assert_asks_again(&mut page);
    give(&page, "one", &["Font"]);
    page.settle();
    page.expect(&[
        "fetch one.ass",
        "overlay 1920x1080",
        "cover 0 by 0 in 0",
        "font Font 4",
        "load 0 one in Arial",
        "layout 0,0 1920x1080",
        "clock 10000 x1 stands",
        "- subtitles mode=render format=ass fonts=1 bytes=3",
    ]);
    assert_never_asks_again(&mut page);
}

/// A track that is taken while the film plays, and a file that the server has made of another one.
#[test]
fn so_is_the_file_of_a_track_that_was_taken_while_the_film_plays() {
    let mut page = showing();
    let converted = Drawn::Text(TextFile {
        mode: "convert",
        ..text_file("two.vtt")
    });
    (page.play.texts.lock().unwrap()).push_back(Err(FetchError::ENDED));
    page.change(converted, true);
    page.settle();
    page.forget();
    assert_asks_again(&mut page);
    give(&page, "two", &[]);
    page.settle();
    let lines = page.diary.read();
    assert_eq!(lines[..2], ["fetch two.vtt", "load 0 two in Arial"]);
}

#[test]
fn so_is_one_that_the_layer_cannot_read() {
    let mut page = Page::new();
    page.diary.answer("load", 0x8007_0057_u32 as i32);
    give(&page, "broken", &[]);
    page.start(text("one.ass"));
    page.settle();
    assert_asks_again(&mut page);
    page.forget();
    give(&page, "broken", &[]);
    page.settle();
    page.expect(&[
        "fetch one.ass",
        "load 0 broken in Arial",
        "- subtitles failed stage=load hr=0x80070057",
    ]);
    assert_never_asks_again(&mut page);
}

#[test]
fn a_file_that_does_not_come_the_second_time_either_is_not_asked_for_again() {
    let mut page = Page::new();
    let mut texts = page.play.texts.lock().unwrap();
    texts.extend([Err(FetchError::FAILED), Err(FetchError::FAILED)]);
    drop(texts);
    page.start(text("one.ass"));
    page.settle();
    page.tick(10_000);
    page.settle();
    let failed = "- subtitles failed stage=fetch hr=0x80131500";
    page.expect(&["fetch one.ass", failed, "fetch one.ass", failed]);
    assert_never_asks_again(&mut page);
    // Another choice of the same track is a new one.
    (page.play.texts.lock().unwrap()).push_back(Err(FetchError::FAILED));
    page.change(text("one.ass"), true);
    page.settle();
    assert_asks_again(&mut page);
}

#[test]
fn a_file_is_not_asked_for_again_once_its_track_or_its_film_is_gone() {
    let failed = || {
        let mut page = Page::new();
        (page.play.texts.lock().unwrap()).push_back(Err(FetchError::FAILED));
        page.start(text("one.ass"));
        page.settle();
        page
    };
    let mut page = failed();
    page.change(Drawn::Nothing, false);
    assert_never_asks_again(&mut page);

    // The film failed, and nothing plays any more.
    let mut page = failed();
    page.moment.mount = 0;
    assert_never_asks_again(&mut page);

    let mut page = failed();
    page.subtitles.close_mount();
    assert_never_asks_again(&mut page);

    // The page went with its media.
    let mut page = failed();
    page.subtitles.drop_layer(false);
    assert_never_asks_again(&mut page);
}

#[test]
fn a_file_that_does_not_come_leaves_the_film_without_subtitles() {
    for (error, line) in [
        (
            FetchError::FAILED,
            "- subtitles failed stage=fetch hr=0x80131500",
        ),
        (
            FetchError::INVALID,
            "- subtitles failed stage=fetch hr=0x80131501",
        ),
        // Out of time.
        (
            FetchError::ENDED,
            "- subtitles failed stage=fetch hr=0x8013153B",
        ),
    ] {
        let mut page = Page::new();
        page.play.texts.lock().unwrap().push_back(Err(error));
        page.start(text("one.ass"));
        page.settle();
        page.expect(&["fetch one.ass", line]);
    }
}

#[test]
fn fonts_that_do_not_come_cost_only_the_fonts() {
    let mut page = Page::new();
    let mut without_fonts = fetched("one", &[]).unwrap_or_else(|_| unreachable!());
    without_fonts.font_error = StageError::new(StageStatus::InvalidJson);
    (page.play.texts.lock().unwrap()).push_back(Ok(without_fonts));
    page.start(text("one.ass"));
    page.settle();
    let lines = page.diary.read();
    assert_eq!(lines[1], "- subtitles failed stage=fonts hr=0x80131501");
    let last = "- subtitles mode=render format=ass fonts=0 bytes=3";
    assert_eq!(lines.last().map(String::as_str), Some(last));
}

#[test]
fn a_font_that_the_layer_refuses_does_not_stop_the_text() {
    let mut page = Page::new();
    page.diary.answer("font", -1);
    give(&page, "one", &["First", "Second"]);
    page.start(text("one.ass"));
    page.settle();
    let lines = page.diary.read();
    assert_eq!(
        lines[3..6],
        ["font First 5", "font Second 6", "load 0 one in Arial"]
    );
}

#[test]
fn a_text_that_the_layer_cannot_read_is_not_told_the_time() {
    let mut page = Page::new();
    page.diary.answer("load", 0x8007_0057_u32 as i32);
    give(&page, "one", &[]);
    page.start(text("one.ass"));
    page.settle();
    let lines = page.diary.read();
    assert_eq!(
        lines[3..],
        [
            "load 0 one in Arial",
            "- subtitles failed stage=load hr=0x80070057"
        ]
    );
}

#[test]
fn without_an_overlay_nothing_is_loaded() {
    let mut page = Page::new();
    page.diary.answer("overlay", -1);
    give(&page, "one", &[]);
    page.start(text("one.ass"));
    page.settle();
    page.expect(&[
        "fetch one.ass",
        "overlay 1920x1080",
        "- subtitles failed stage=load hr=0x80004005",
    ]);
}

#[test]
fn a_new_mount_ends_the_old_ones_fetch() {
    let mut page = Page::new();
    page.start(text("one.ass"));
    page.remount(text("two.ass"));
    page.work();
    page.step();
    page.expect(&["fetch one.ass", "cancelled"]);
    give(&page, "two", &[]);
    page.settle();
    assert!(
        page.diary
            .read()
            .contains(&"load 0 two in Arial".to_owned())
    );
}

#[test]
fn a_file_that_comes_after_a_failure_of_the_mount_is_not_drawn() {
    let mut page = Page::new();
    give(&page, "one", &[]);
    page.start(text("one.ass"));
    page.work();
    page.subtitles.step(&Moment {
        mount: 0,
        ..page.moment
    });
    assert_eq!(page.waiting_jobs(), 0);
    page.expect(&["fetch one.ass"]);
}

#[test]
fn an_old_mounts_text_is_cleared_before_the_next_ones_comes_up() {
    let mut page = showing();
    page.remount(text("one.ass"));
    // A worker reads the text while the film gets its next mount.
    page.remount(text("one.ass"));
    assert_eq!(page.waiting_jobs(), 1, "one text at a time");
    page.forget();
    page.work();
    page.step();
    page.expect(&["load 0 one in Arial", "clear"]);
    page.settle();
    page.expect(&[
        "load 0 one in Arial",
        "layout 0,0 1920x1080",
        "clock 10000 x1 stands",
        "- subtitles mode=render format=ass fonts=1 bytes=3",
    ]);
}

#[test]
fn a_worker_finds_an_overlay_that_went_closed() {
    let mut page = showing();
    page.remount(text("one.ass"));
    page.forget();
    page.subtitles.drop_layer(false);
    page.work();
    page.step();
    page.expect(&["bind 0", "overlay gone"]);
}

#[test]
fn a_job_that_is_lost_holds_nothing_up() {
    let mut page = Page::new();
    page.start(text("one.ass"));
    page.lose_job();
    page.step();
    page.expect(&["- subtitles failed stage=fetch hr=0x8000FFFF"]);
    give(&page, "two", &[]);
    page.remount(text("two.ass"));
    page.work();
    page.step();
    page.lose_job();
    page.step();
    let lines = page.diary.read();
    let last = "- subtitles failed stage=load hr=0x8000FFFF";
    assert_eq!(lines.last().map(String::as_str), Some(last));
    give(&page, "three", &[]);
    page.remount(text("three.ass"));
    page.settle();
    assert!(
        page.diary
            .read()
            .contains(&"load 0 three in Arial".to_owned())
    );
}

#[test]
fn a_file_that_nobody_needs_is_freed() {
    let mut page = showing();
    let kept = Arc::downgrade(&page.subtitles.texts.kept.as_ref().unwrap().staged);
    page.subtitles.drop_layer(false);
    assert!(kept.upgrade().is_none());
}
