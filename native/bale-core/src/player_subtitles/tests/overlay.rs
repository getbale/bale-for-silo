use super::page::*;
use crate::player_subtitles::drawn::Drawn;
use crate::player_subtitles::layout::Panel;

#[test]
fn a_film_without_subtitles_makes_no_overlay() {
    let mut page = Page::new();
    page.start(Drawn::Nothing);
    page.subtitles.set_layout(PANEL);
    page.subtitles.set_covered(true, 160);
    page.moment.is_playing = true;
    page.tick(100);
    page.subtitles.clear();
    page.subtitles.drop_layer(false);
    page.expect(&[]);
}

#[test]
fn an_overlay_that_comes_up_under_the_controls_knows_of_them() {
    let mut page = Page::new();
    page.subtitles.set_covered(true, 160);
    page.start(Drawn::InFile(2));
    page.expect(&[
        "overlay 1920x1080",
        "cover 216 by 190 in 0",
        "bind 1",
        "layout 0,0 1920x1080",
        "clock 10000 x1 stands",
        "- subtitles mode=render format=bitmap stream=2",
    ]);
    page.subtitles.set_covered(false, 160);
    page.subtitles.set_covered(true, 0);
    page.expect(&["cover 0 by 0 in 160", "cover 216 by 190 in 0"]);
}

#[test]
fn the_layer_hears_the_clock_when_it_changes_and_once_a_second() {
    let mut page = Page::new();
    page.start(Drawn::InFile(2));
    page.forget();
    page.tick(100);
    page.expect(&[]);

    page.moment.is_playing = true;
    page.tick(100);
    page.expect(&["clock 10000 x1 plays"]);
    for _ in 0..9 {
        page.moment.position += 0.1;
        page.tick(100);
    }
    page.expect(&[]);
    page.moment.position = 11.0;
    page.tick(100);
    page.expect(&["clock 11000 x1 plays"]);

    page.moment.rate = 1.5;
    page.tick(1);
    page.expect(&["clock 11000 x1.5 plays"]);
    page.moment.is_playing = false;
    page.tick(1);
    page.expect(&["clock 11000 x1.5 stands"]);
}

#[test]
fn a_seek_tells_the_clock_only_when_it_ends() {
    let mut page = Page::new();
    page.start(Drawn::InFile(2));
    page.forget();
    page.moment.is_seeking = true;
    page.moment.is_playing = true;
    page.tick(5000);
    page.expect(&[]);
    // The end of a seek is told while the player still counts it as running.
    page.seek(500.0);
    page.expect(&["clock 500000 x1 plays"]);
}

#[test]
fn another_panel_or_video_is_laid_out_at_once() {
    let mut page = Page::new();
    page.start(Drawn::InFile(2));
    page.forget();
    page.subtitles.set_layout(Panel {
        video_width: 1440,
        video_height: 1080,
        ..PANEL
    });
    page.expect(&["layout 240,0 1440x1080"]);
}

#[test]
fn clearing_takes_the_pictures_off_too_and_keeps_the_overlay() {
    let mut page = Page::new();
    page.start(Drawn::InFile(2));
    page.forget();
    page.subtitles.clear();
    page.expect(&["bind 0", "clear"]);
    // The same overlay under another token.
    page.remount(Drawn::InFile(3));
    page.expect(&[
        "bind 0",
        "clear",
        "bind 2",
        "layout 0,0 1920x1080",
        "clock 10000 x1 stands",
        "- subtitles mode=render format=bitmap stream=3",
    ]);
}

#[test]
fn the_layer_goes_with_the_players_media_and_the_next_one_hears_everything_anew() {
    let mut page = Page::new();
    page.start(Drawn::InFile(2));
    page.forget();
    page.subtitles.drop_layer(true);
    page.expect(&["bind 0", "overlay gone"]);
    page.remount(Drawn::InFile(2));
    page.expect(&[
        "overlay 1920x1080",
        "cover 0 by 0 in 0",
        "bind 2",
        "layout 0,0 1920x1080",
        "clock 10000 x1 stands",
        "- subtitles mode=render format=bitmap stream=2",
    ]);
}

#[test]
fn closing_the_page_ends_the_captions_decoder_before_the_overlay() {
    let mut page = Page::new();
    page.start(Drawn::InFile(2));
    page.subtitles.open_captions(1, Some("h264"), &page.moment);
    page.forget();
    let diary = page.diary.clone();
    drop(page);
    assert_eq!(diary.read(), ["decoder gone", "bind 0", "overlay gone"]);
}

#[test]
fn an_overlay_waits_for_the_call_that_runs_before_it_goes() {
    use crate::player_subtitles::layer::{CLOSED, Shared};
    use std::sync::mpsc::channel;
    use std::time::Duration;

    let shared = Shared::new(1, ());
    let worker = shared.clone();
    let (began, begins) = channel();
    let (finish, finishes) = channel::<()>();
    let (gone, is_gone) = channel();
    std::thread::scope(|scope| {
        scope.spawn(move || {
            worker.call(|()| {
                began.send(()).unwrap();
                finishes.recv().unwrap();
                0
            });
            is_gone.recv().unwrap();
            assert_eq!(worker.call(|()| 0), CLOSED);
        });
        begins.recv().unwrap();
        // Another call may run meanwhile.
        assert_eq!(shared.call(|()| 7), 7);
        let (destroyed, is_destroyed) = channel();
        scope.spawn(move || {
            shared.destroy();
            destroyed.send(()).unwrap();
        });
        assert!(
            is_destroyed
                .recv_timeout(Duration::from_millis(50))
                .is_err()
        );
        finish.send(()).unwrap();
        is_destroyed.recv().unwrap();
        gone.send(()).unwrap();
    });
}
