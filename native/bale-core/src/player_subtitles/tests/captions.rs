use super::page::*;
use crate::player_subtitles::captions::Pick;
use crate::player_subtitles::drawn::Drawn;

/// Track indexes of the subtitle menu.
const OFF: i32 = -1;
const CC1: i32 = -2;
const CC3: i32 = -4;

/// A film whose video has captions on these channels, without a subtitle of the server's.
fn found(seen: u32) -> Page {
    let mut page = Page::new();
    page.play.is_served(Drawn::Nothing, false);
    page.subtitles.start(page.start_of(), &page.moment);
    page.subtitles.open_captions(1, Some("h264"), &page.moment);
    page.subtitles.opened(1, false);
    page.diary.see(seen);
    assert!(page.tick(0));
    page.forget();
    page
}

fn pick(page: &mut Page, index: i32) -> Pick {
    page.subtitles.pick(index, &page.moment)
}

/// Another mount of the same play.
fn remount(page: &mut Page) {
    page.subtitles.close_mount();
    page.subtitles.clear();
    page.moment.mount += 1;
    page.subtitles.start(page.start_of(), &page.moment);
    let mount = page.moment.mount;
    let opened = page
        .subtitles
        .open_captions(mount, Some("h264"), &page.moment);
    assert!(opened.is_some());
    page.subtitles.opened(mount, false);
}

fn is_on(page: &Page) -> bool {
    page.subtitles.captions().is_selected
}

#[test]
fn every_mount_that_ffmpeg_reads_has_a_decoder_and_a_token_of_its_own() {
    let mut page = Page::new();
    page.start(Drawn::Nothing);
    let tokens: Vec<_> = ["h264", "hevc", "mpeg2video"]
        .map(|codec| page.subtitles.open_captions(1, Some(codec), &page.moment))
        .into_iter()
        .flatten()
        .collect();
    assert_eq!(tokens.len(), 3);
    assert!(tokens.is_sorted_by(|a, b| a < b));
    assert!((1..=999_999_999).contains(&tokens[0]));
    page.forget();
    for codec in [Some("av1"), Some("vp9"), Some("vc1"), Some(""), None] {
        let opened = page.subtitles.open_captions(1, codec, &page.moment);
        assert_eq!(opened, None);
    }
    page.expect(&[]);
    page.subtitles.close_mount();
    page.expect(&["decoder gone"]);
    // The mount is gone, and so is whatever comes late for it.
    let late = page.subtitles.open_captions(1, Some("h264"), &page.moment);
    assert_eq!(late, None);
    page.expect(&[]);
}

#[test]
fn a_decoder_is_set_to_its_channel_before_the_source_has_its_token() {
    let mut page = Page::new();
    page.start(Drawn::Nothing);
    page.subtitles.open_captions(1, Some("h264"), &page.moment);
    page.expect(&["decoder", "register", "select 1"]);
    for fails in ["register", "select"] {
        let mut page = Page::new();
        page.diary.answer(fails, -1);
        page.start(Drawn::Nothing);
        let opened = page.subtitles.open_captions(1, Some("h264"), &page.moment);
        assert_eq!(opened, None);
        assert_eq!(page.diary.read().last().unwrap(), "decoder gone");
    }
    let mut page = Page::new();
    page.diary.answer("decoder", -1);
    page.start(Drawn::Nothing);
    let opened = page.subtitles.open_captions(1, Some("h264"), &page.moment);
    assert_eq!(opened, None);
    page.expect(&["decoder"]);
}

#[test]
fn the_decoder_is_asked_once_a_second_until_every_channel_was_found() {
    let mut page = Page::new();
    page.start(Drawn::Nothing);
    page.subtitles.open_captions(1, Some("h264"), &page.moment);
    page.forget();
    assert!(!page.tick(0));
    assert!(!page.tick(999));
    page.expect(&["look"]);
    // Data that says nothing and CEA-708 are no channel.
    page.diary.see(1 << 8 | 1 << 9);
    assert!(!page.tick(1));
    page.diary.see(0b0101 | 1 << 8);
    assert!(page.tick(1000));
    assert!(!page.tick(1000));
    page.expect(&[
        "look",
        "look",
        "- closed captions found channel=cc1,cc3",
        "look",
    ]);
    page.diary.see(0b1111);
    assert!(page.tick(1000));
    assert!(!page.tick(1000));
    page.expect(&["look", "- closed captions found channel=cc2,cc4"]);
    assert_eq!(page.subtitles.captions().found, 0b1111);
}

#[test]
fn a_seek_does_not_stop_the_search_but_its_end_is_no_tick() {
    let mut page = Page::new();
    page.start(Drawn::Nothing);
    page.subtitles.open_captions(1, Some("h264"), &page.moment);
    page.forget();
    page.seek(20.0);
    page.expect(&[]);
    page.moment.is_seeking = true;
    page.tick(0);
    page.expect(&["look"]);
}

#[test]
fn captions_that_are_picked_come_up_at_once() {
    let mut page = found(0b0101);
    page.moment.timeline_offset = 4.0;
    assert_eq!(pick(&mut page, CC3), Pick::CaptionsOn);
    page.expect(&[
        "select 3",
        "- closed captions picked channel=cc3",
        "overlay 1920x1080",
        "cover 0 by 0 in 0",
        "attach in Arial",
        "layout 0,0 1920x1080",
        // Their times are the source's, which begin at second 4 of the film.
        "clock 6000 x1 stands",
        "- subtitles mode=render format=cea608 channel=cc3",
    ]);
    assert_eq!(pick(&mut page, CC3), Pick::Nothing);
    page.expect(&["- closed captions already on channel=cc3"]);
    // Another channel while one is on.
    assert_eq!(pick(&mut page, CC1), Pick::CaptionsOn);
    page.expect(&[
        "select 1",
        "- closed captions picked channel=cc1",
        "attach in Arial",
        "layout 0,0 1920x1080",
        "clock 6000 x1 stands",
        "- subtitles mode=render format=cea608 channel=cc1",
    ]);
}

#[test]
fn only_a_channel_that_was_found_in_an_open_film_can_be_picked() {
    let mut page = found(0b0001);
    assert_eq!(pick(&mut page, CC3), Pick::Nothing);
    page.moment.mount = 0;
    assert_eq!(pick(&mut page, CC1), Pick::Nothing);
    page.expect(&[]);

    let mut page = Page::new();
    page.start(Drawn::Nothing);
    page.subtitles.open_captions(1, Some("h264"), &page.moment);
    page.diary.see(1);
    page.tick(0);
    page.forget();
    assert_eq!(pick(&mut page, CC1), Pick::Nothing);
    page.subtitles.opened(1, false);
    assert_eq!(pick(&mut page, CC1), Pick::CaptionsOn);
}

#[test]
fn off_ends_captions_at_once_and_keeps_their_channel() {
    let mut page = found(0b0101);
    assert_eq!(pick(&mut page, OFF), Pick::AskServer);
    pick(&mut page, CC3);
    page.forget();
    assert_eq!(pick(&mut page, OFF), Pick::AskServerCaptionsOff);
    page.expect(&["detach", "- closed captions off"]);
    let state = page.subtitles.captions();
    assert_eq!(
        (state.is_selected, state.channel, state.found),
        (false, 3, 0b0101)
    );
    // The next mount's decoder is on the last channel picked, and draws nothing.
    remount(&mut page);
    let lines = page.diary.read();
    assert!(lines.contains(&"select 3".to_owned()));
    assert!(!lines.iter().any(|line| line.starts_with("attach")));
}

#[test]
fn a_subtitle_of_the_servers_ends_captions_once_a_plan_plays_it() {
    let mut page = found(0b0001);
    pick(&mut page, CC1);
    page.forget();
    assert_eq!(pick(&mut page, 0), Pick::AskServer);
    assert!(is_on(&page), "the server may refuse");
    page.expect(&[]);
    page.play.windows.lock().unwrap().push_back(window(1));
    page.change(Drawn::Pictures("one.sup".into()), true);
    let lines = page.diary.read();
    assert_eq!(lines[..2], ["bind 0", "clear"]);
    let last = ["detach", "- closed captions off", "clock 10000 x1 stands"];
    assert_eq!(lines[lines.len() - 3..], last);
    assert!(!is_on(&page));
}

#[test]
fn captions_stay_on_when_the_server_turned_its_subtitle_off() {
    let mut page = found(0b0001);
    page.play.is_served(Drawn::Nothing, true);
    assert_eq!(pick(&mut page, CC1), Pick::TurnOffServers);
    page.expect(&[
        "select 1",
        "- closed captions picked channel=cc1; turning the server subtitle off first",
    ]);
    page.change(Drawn::Nothing, false);
    page.subtitles.settle_pick();
    page.expect(&[
        "overlay 1920x1080",
        "cover 0 by 0 in 0",
        "attach in Arial",
        "layout 0,0 1920x1080",
        "clock 10000 x1 stands",
        "- subtitles mode=render format=cea608 channel=cc1",
        "clock 10000 x1 stands",
    ]);
    assert!(is_on(&page));
}

#[test]
fn captions_go_off_again_when_the_servers_subtitle_stays() {
    let mut page = found(0b1001);
    page.play.is_served(Drawn::Nothing, true);
    assert_eq!(pick(&mut page, -5), Pick::TurnOffServers);
    page.forget();
    page.subtitles.settle_pick();
    page.expect(&["- closed captions not on: the server subtitle stayed"]);
    let state = page.subtitles.captions();
    assert_eq!((state.is_selected, state.channel), (false, 4));
}

#[test]
fn another_mount_of_the_play_draws_the_picked_channel_from_its_first_packet() {
    let mut page = found(0b0101);
    pick(&mut page, CC3);
    page.forget();
    remount(&mut page);
    page.expect(&[
        "decoder gone",
        "bind 0",
        "clear",
        "decoder",
        "register",
        "select 3",
        "attach in Arial",
        "layout 0,0 1920x1080",
        "clock 10000 x1 stands",
        "- subtitles mode=render format=cea608 channel=cc3",
    ]);
}

#[test]
fn a_mount_without_a_decoder_says_that_its_captions_are_missing() {
    let mut page = found(0b0001);
    pick(&mut page, CC1);
    page.subtitles.close_mount();
    page.subtitles.clear();
    page.moment.mount = 2;
    page.subtitles.start(page.start_of(), &page.moment);
    page.forget();
    page.subtitles.open_captions(2, None, &page.moment);
    page.expect(&["- closed captions unavailable on this route"]);
    page.change(Drawn::Nothing, false);
    page.expect(&[
        "bind 0",
        "clear",
        "- closed captions unavailable on this mount",
        "clock 10000 x1 stands",
    ]);
    assert!(is_on(&page));
}

#[test]
fn a_new_play_begins_without_captions() {
    let mut page = found(0b0101);
    pick(&mut page, CC3);
    page.subtitles.begin_play();
    assert_eq!(page.subtitles.captions(), Default::default());
}

#[test]
fn captions_wait_until_an_earlier_text_has_been_read() {
    let mut page = found(0b0001);
    (page.play.texts.lock().unwrap()).push_back(fetched("one", &[]));
    page.change(Drawn::Text(text_file("one.ass")), true);
    page.work();
    page.step();
    // The text is being read as the server turns it off for captions.
    page.forget();
    assert_eq!(pick(&mut page, CC1), Pick::TurnOffServers);
    page.change(Drawn::Nothing, false);
    let lines = page.diary.read();
    assert!(!lines.contains(&"attach in Arial".to_owned()));
    page.settle();
    page.expect(&[
        "load 0 one in Arial",
        // It is no longer wanted.
        "clear",
        "attach in Arial",
        "layout 0,0 1920x1080",
        "clock 10000 x1 stands",
        "- subtitles mode=render format=cea608 channel=cc1",
    ]);
}

#[test]
fn captions_that_went_off_while_they_waited_are_not_drawn() {
    let mut page = found(0b0001);
    (page.play.texts.lock().unwrap()).push_back(fetched("one", &[]));
    page.change(Drawn::Text(text_file("one.ass")), false);
    page.work();
    page.step();
    pick(&mut page, CC1);
    pick(&mut page, OFF);
    page.settle();
    let lines = page.diary.read();
    assert!(!lines.iter().any(|line| line.starts_with("attach")));
}

#[test]
fn captions_that_cannot_be_drawn_say_why() {
    for (call, line) in [
        ("overlay", "- subtitles failed stage=captions hr=0x80004005"),
        ("attach", "- subtitles failed stage=captions hr=0x80070057"),
    ] {
        let mut page = found(0b0001);
        page.diary.answer(call, 0x8007_0057_u32 as i32);
        pick(&mut page, CC1);
        assert_eq!(page.diary.read().last().unwrap(), line);
        // Nothing was drawn, so nothing goes.
        pick(&mut page, OFF);
        page.expect(&[]);
    }
}
