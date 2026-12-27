use super::page::*;
use crate::player_subtitles::drawn::Drawn;
use crate::player_subtitles::mount::PicturesInFile;
use crate::player_subtitles::{Start, Started};

const PLAYS: Started = Started {
    pictures: Some(PicturesInFile {
        stream: 2,
        token: 1,
    }),
    needs_new_plan: false,
};

#[test]
fn the_source_hands_over_the_plans_stream_under_a_token_of_its_own() {
    let mut page = Page::new();
    page.moment.position = 95.0;
    assert_eq!(page.start(Drawn::InFile(2)), PLAYS);
    page.expect(&[
        "overlay 1920x1080",
        "cover 0 by 0 in 0",
        "bind 1",
        "layout 0,0 1920x1080",
        "clock 95000 x1 stands",
        "- subtitles mode=render format=bitmap stream=2",
    ]);
    let next = page.remount(Drawn::InFile(2)).pictures;
    assert_eq!(next.map(|pictures| pictures.token), Some(2));
}

#[test]
fn tokens_stay_in_the_wrappers_range() {
    let mut page = Page::new();
    page.subtitles.picture_token = 999_999_998;
    let tokens = [(); 2].map(|()| page.remount(Drawn::InFile(2)).pictures.unwrap().token);
    assert_eq!(tokens, [999_999_999, 1]);
}

#[test]
fn a_mount_that_cannot_draw_the_track_asks_for_another_plan_before_it_plays() {
    let failures: [(&str, &[&str], &str); 5] = [
        ("route", &["- subtitles failed stage=embedded route"], ""),
        (
            "overlay",
            &[
                "overlay 1920x1080",
                "- subtitles failed stage=embedded hr=0x80004005",
            ],
            "overlay",
        ),
        (
            "bind",
            &[
                "overlay 1920x1080",
                "cover 0 by 0 in 0",
                "bind 1",
                "- subtitles failed stage=embedded hr=0x80070057",
            ],
            "bind",
        ),
        (
            "plan_delivery",
            &["- subtitles failed stage=embedded plan_delivery"],
            "",
        ),
        (
            "plan_stream_index",
            &["- subtitles failed stage=embedded plan_stream_index"],
            "",
        ),
    ];
    for (stage, lines, fails) in failures {
        let mut page = Page::new();
        if !fails.is_empty() {
            page.diary.answer(fails, 0x8007_0057_u32 as i32);
        }
        page.play.is_served(
            match stage {
                "plan_delivery" => Drawn::Unplayable("delivery"),
                "plan_stream_index" => Drawn::Unplayable("stream_index"),
                _ => Drawn::InFile(2),
            },
            true,
        );
        let start = Start {
            is_ffmpeg: stage != "route",
            ..page.start_of()
        };
        assert_eq!(
            page.subtitles.start(start, &page.moment),
            Started::default()
        );
        page.expect(lines);
        assert!(page.subtitles.opened(1, false));
        let line = format!("- embedded subtitle unavailable stage={stage}; replanning");
        page.expect(&[&line]);
    }
}

#[test]
fn a_spent_recovery_leaves_the_film_playing_without_subtitles() {
    let mut page = Page::new();
    page.start(Drawn::Unplayable("delivery"));
    page.forget();
    assert!(!page.subtitles.opened(1, true));
    page.expect(&[
        "- embedded subtitle unavailable stage=plan_delivery; recovery spent, playing without subtitles",
    ]);
}

#[test]
fn a_stream_that_ffmpeg_did_not_find_is_a_failure_of_the_mount() {
    let mut page = Page::new();
    page.start(Drawn::InFile(2));
    page.forget();
    page.subtitles.found_streams(1, &[1, 2]);
    assert!(!page.subtitles.opened(1, false));
    page.expect(&[]);

    page.remount(Drawn::InFile(2));
    page.forget();
    page.subtitles.found_streams(2, &[0, 3]);
    assert!(page.subtitles.opened(2, false));
    page.expect(&[
        "- subtitles failed stage=embedded inventory",
        "- embedded subtitle unavailable stage=inventory; replanning",
    ]);
}

#[test]
fn a_mount_without_such_a_track_has_nothing_to_find() {
    let mut page = Page::new();
    page.start(Drawn::Nothing);
    page.subtitles.found_streams(1, &[]);
    assert!(!page.subtitles.opened(1, false));
    page.expect(&[]);
}

#[test]
fn an_older_mount_has_no_say() {
    let mut page = Page::new();
    page.start(Drawn::Unplayable("delivery"));
    page.remount(Drawn::Nothing);
    page.forget();
    page.subtitles.found_streams(1, &[]);
    assert!(!page.subtitles.opened(1, false));
    page.expect(&[]);
}

/// The debug server's film has no plan, and so no other plan either.
#[test]
fn a_film_without_a_plan_draws_the_stream_that_is_named() {
    let mut page = Page::new();
    let start = Start {
        play: None,
        stream: Some(2),
        ..page.start_of()
    };
    assert_eq!(page.subtitles.start(start, &page.moment), PLAYS);
    page.forget();
    page.subtitles.found_streams(1, &[]);
    assert!(!page.subtitles.opened(1, false));
    page.expect(&["- subtitles failed stage=embedded inventory"]);
}

#[test]
fn a_change_in_place_that_fails_asks_for_another_plan_at_once() {
    let mut page = Page::new();
    page.start(Drawn::Nothing);
    page.subtitles.opened(1, false);
    let changed = page.change(Drawn::Unplayable("stream_index"), true);
    assert!(changed.needs_new_plan);
    page.expect(&[
        "- subtitles failed stage=embedded plan_stream_index",
        "- embedded subtitle unavailable stage=plan_stream_index; replanning",
    ]);
}
