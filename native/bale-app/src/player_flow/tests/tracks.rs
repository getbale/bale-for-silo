//! Other audio tracks and subtitles while the film plays.

use bale_core::player_subtitles::captions::Pick;

use super::bench::{Bench, Says};
use super::plans::{Delivery, unavailable};
use crate::player_face::facts::Media;
use crate::player_face::request::Request;
use crate::player_flow::debug::Command;
use crate::player_flow::errors::Trouble;
use crate::player_flow::films::{AudioPick, FilmNews};
use crate::player_flow::order::Event;

fn offline() -> Trouble {
    Trouble {
        is_network: true,
        ..Trouble::new("HttpRequestException", 0x8013_1500_u32.cast_signed())
    }
}

/// The film can switch its audio by itself.
fn original() -> Bench {
    let mut bench = Bench::playing(Delivery::Original);
    bench.world.switches_audio = true;
    bench
}

fn audio(bench: &mut Bench, track: i32) {
    bench.ask(Request::PickAudio(track));
}

fn subtitle(bench: &mut Bench, row: i32) {
    bench.ask(Request::PickSubtitle(row));
}

#[test]
fn an_original_switches_its_audio_by_itself() {
    let mut bench = original();
    audio(&mut bench, 1);
    bench.assert_order(&[
        "pick Audio 1",
        "film 1 audio 1",
        "switched audio 1",
        "controls TakePlan",
        "player: audio switched locally audio=1",
        "TracksSaved",
        "ask save",
        "controls ShowTracks",
        "controls PickEnded",
        "player: audio preference saved",
    ]);
    bench.assert_never("ask plan");
    bench.assert_never("film 1 pause");
}

#[test]
fn the_server_hears_of_the_switch_once_the_film_has_moved_on() {
    let mut bench = original();
    audio(&mut bench, 1);
    bench.pass(2_900);
    bench.assert_never("ask plan");
    bench.pass(500);
    bench.assert_order(&[
        "ask plan audio report 13 1",
        "take plan",
        "controls TakePlan",
        "player: audio switch reported audio=1",
        "controls ShowTracks",
    ]);
    // The quality controller hears of no plan, as it was.
    bench.assert_never("player: plan summary");
    bench.assert_never("film 1 close");
}

#[test]
fn a_paused_film_reports_its_switch_after_a_while() {
    let mut bench = original();
    bench.ask(Request::Toggle("remote"));
    audio(&mut bench, 1);
    bench.pass(2_900);
    bench.assert_never("ask plan");
    bench.pass(500);
    assert!(bench.did("ask plan audio report 10 1"));
}

#[test]
fn a_film_that_does_not_settle_reports_nothing() {
    let mut bench = original();
    audio(&mut bench, 1);
    bench.film().now.media = Media::Buffering;
    bench.pass(21_000);
    assert!(bench.did("player: audio report skipped; the player did not settle"));
    bench.assert_never("ask plan");
}

#[test]
fn a_report_never_waits_behind_another_flow() {
    let mut bench = original();
    audio(&mut bench, 1);
    bench.pass(2_900);
    bench.hold("film seek").ask(Request::SeekTo(900.0));
    bench.pass(500);
    assert!(bench.did("player: audio report skipped; the player is busy"));
}

#[test]
fn another_switch_meanwhile_makes_the_first_report_needless() {
    let mut bench = original();
    audio(&mut bench, 1);
    bench.pass(1_000);
    audio(&mut bench, 0);
    bench.pass(5_000);
    let asked = bench.asked();
    let reports: Vec<_> = asked.iter().filter(|a| a.contains("report")).collect();
    assert_eq!(reports, [&"plan audio report 14 0"]);
}

#[test]
fn a_report_that_changes_the_stream_mounts_the_answer() {
    let mut bench = original();
    audio(&mut bench, 1);
    bench.says("plan", Says::Changes("delivery"));
    bench.pass(3_500);
    bench.assert_order(&[
        "player: audio report answer changes delivery delivery=original_http reason=fits; remounting",
        "film 1 pause",
        "subtitles DropLayer",
        "film 1 close",
        "take plan",
        "film 2 open",
        "controls ShowTracks",
    ]);
}

#[test]
fn a_report_that_fails_leaves_the_switch() {
    let mut bench = original();
    audio(&mut bench, 1);
    bench.says("plan", Says::Decides(unavailable("No.")));
    bench.pass(3_500);
    let line =
        "player: audio report outcome=adaptation_unavailable refused; the local switch stays";
    assert!(bench.did(line));

    let mut bench = original();
    audio(&mut bench, 1);
    bench.hold("plan").pass(3_100);
    bench.pass(5_000);
    assert!(bench.did("player: audio report timed out; the local switch stays"));

    let mut bench = original();
    audio(&mut bench, 1);
    bench.fails("plan", offline());
    bench.pass(3_500);
    assert!(bench.did("player: audio report type=HttpRequestException"));
    bench.assert_never("film 1 close");
}

#[test]
fn a_switch_into_dolby_opens_the_same_plan_anew() {
    let mut bench = original();
    let reopens = AudioPick::Reopens { from: Some(0) };
    bench.says("film audio", Says::News(FilmNews::Audio(reopens)));
    audio(&mut bench, 1);
    bench.assert_order(&[
        "player: audio switch into Dolby reopens at position from=0 to=1",
        "film 1 pause",
        "subtitles DropLayer",
        "film 1 close",
        "switched audio 1",
        "TracksSaved",
        "film 2 read 10",
        "film 2 play",
        "player: audio reopen opened ms=0",
        "controls ShowTracks",
        "controls PickEnded",
    ]);
    bench.assert_never("ask plan");
    bench.pass(4_000);
    assert!(bench.did("ask plan audio report 13"));
}

#[test]
fn a_film_that_cannot_switch_asks_the_server() {
    let mut bench = original();
    let failed = AudioPick::Failed { is_decoder: false };
    bench.says("film audio", Says::News(FilmNews::Audio(failed)));
    audio(&mut bench, 1);
    bench.assert_order(&[
        "player: local audio switch unavailable; replanning",
        "ask plan tracks 10 Some(1) None",
        "player: track change outcome=playable audio=1 subtitle=-",
        "film 1 pause",
        "subtitles DropLayer",
        "HideVersionNotice",
        "film 1 close",
        "take plan",
        "controls TakePlan",
        "film 2 read 10",
        "TracksSaved",
        "film 2 play",
        "controls ShowTracks",
        "controls PickEnded",
    ]);
}

#[test]
fn a_subtitle_changes_in_the_open_film() {
    let mut bench = Bench::playing(Delivery::Original);
    subtitle(&mut bench, 3);
    bench.assert_order(&[
        "subtitles Pick 3",
        "pick Subtitle 3",
        "ask plan tracks 10 None Some(3)",
        "player: track change outcome=playable audio=- subtitle=3",
        "take plan",
        "controls TakePlan",
        "subtitles Change",
        "player: subtitle switched in place",
        "TracksSaved",
        "controls ShowTracks",
        "controls PickEnded",
    ]);
    bench.assert_never("film 1");
    // As it was: the quality controller hears of no plan.
    bench.assert_never("player: plan summary");
}

#[test]
fn a_subtitle_that_changes_the_stream_mounts_it() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.says("plan", Says::Changes("video"));
    subtitle(&mut bench, 3);
    bench.assert_order(&[
        "player: subtitle answer changes video; remounting",
        "film 1 close",
        "film 2 open",
    ]);
}

#[test]
fn a_picked_subtitle_that_cannot_be_drawn_is_recovered_from() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.world.subtitle_fails = true;
    subtitle(&mut bench, 3);
    bench.assert_order(&[
        "subtitles Change",
        "ask plan failure 10 subtitle_embedded_failed",
        "player: opened",
    ]);
}

#[test]
fn a_track_that_plays_is_only_saved() {
    let mut bench = original();
    audio(&mut bench, 0);
    bench.assert_order(&[
        "pick Audio 0",
        "TracksSaved",
        "ask save",
        "controls PickEnded",
    ]);
    bench.assert_never("film 1");
    bench.assert_never("ask plan");
}

#[test]
fn a_pick_while_something_else_has_the_film_is_dropped() {
    let mut bench = Bench::playing(Delivery::Remux);
    bench.hold("plan").ask(Request::SeekTo(900.0));
    audio(&mut bench, 1);
    bench.assert_order(&["player: track change busy", "controls PickEnded"]);
    bench.assert_never("pick Audio");
}

#[test]
fn a_pick_that_comes_to_nothing_is_forgotten() {
    let mut bench = Bench::playing(Delivery::Remux);
    bench.says("plan", Says::Decides(unavailable("No.")));
    audio(&mut bench, 1);
    bench.assert_order(&[
        "player: track change refused; playback continues unchanged",
        "forget pick",
        "controls PickEnded",
    ]);
    bench.forget();
    bench.fails("plan", offline());
    audio(&mut bench, 1);
    bench.assert_order(&[
        "player: track change type=",
        "forget pick",
        "controls PickEnded",
    ]);
    bench.forget();
    // Too late, and nobody says so.
    bench.hold("plan");
    audio(&mut bench, 1);
    bench.pass(15_000);
    bench.assert_order(&["call off", "forget pick", "controls PickEnded"]);
    assert!(bench.log().is_empty());
    bench.let_go("plan");
    bench.assert_never("film 1");
}

#[test]
fn a_change_of_tracks_can_be_left_at_every_step() {
    let go = |bench: &mut Bench| audio(bench, 1);
    let steps = ["plan", "close", "read", "open"];
    Bench::leave_at_every_step(&steps, || Bench::playing(Delivery::Remux), go);
    Bench::leave_at_every_step(&["film audio"], original, go);
}

/// The film ends a pick that never comes: it is gone.
#[test]
fn a_film_that_fails_during_its_switch_is_recovered_from_after_it() {
    let mut bench = original();
    bench.hold("film audio");
    audio(&mut bench, 1);
    bench.hear(FilmNews::Broke);
    bench.let_go("film audio");
    bench.assert_order(&["forget pick", "player: failed hr=", "ask plan failure 10"]);
    bench.assert_never("switched audio");
}

#[test]
fn a_seek_during_a_change_is_the_new_films_place() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.hold("plan");
    audio(&mut bench, 1);
    bench.ask(Request::SeekTo(900.0));
    bench.pass(100);
    assert_eq!(bench.world.facts.unwrap().skip_target, 900.0);
    bench.let_go("plan");
    bench.assert_order(&["ask plan tracks 10", "film 2 read 900", "film 2 play"]);
    bench.assert_never("film 2 seek");
    bench.assert_never("player: skip not completed");
}

#[test]
fn a_seek_the_new_film_cannot_take_follows_it() {
    let mut bench = Bench::playing(Delivery::Remux);
    bench.hold("plan");
    audio(&mut bench, 1);
    bench.ask(Request::SeekTo(900.0));
    bench.let_go("plan");
    bench.assert_order(&[
        "ask plan tracks 10",
        "film 2 open from 8",
        "ask plan seek 900",
        "film 3",
    ]);
}

#[test]
fn a_change_begins_at_a_seek_that_has_not_landed() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.hold("film seek").ask(Request::SeekTo(900.0));
    bench.pass(10_000);
    audio(&mut bench, 1);
    assert!(bench.did("ask plan tracks 900"));
}

#[test]
fn a_kept_seek_outlives_a_change_that_is_refused() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.hold("plan");
    audio(&mut bench, 1);
    bench.ask(Request::SeekTo(900.0));
    bench.says("plan", Says::Decides(unavailable("No.")));
    bench.let_go("plan");
    bench.assert_order(&["player: track change refused", "film 1 seek 900"]);
}

#[test]
fn closed_captions_are_the_consoles_own() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.world.pick = Pick::CaptionsOn;
    subtitle(&mut bench, -2);
    assert_eq!(
        bench.world.trace,
        [
            "subtitles Pick -2",
            "controls ShowTracks",
            "controls PickEnded"
        ]
    );
}

#[test]
fn a_subtitle_of_the_servers_goes_off_first_and_nobody_remembers_that() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.world.pick = Pick::TurnOffServers;
    subtitle(&mut bench, -2);
    bench.assert_order(&[
        "ask plan tracks 10 None Some(-1)",
        "subtitles SettlePick",
        "controls ShowTracks",
        "controls PickEnded",
    ]);
    bench.assert_never("pick Subtitle");
    bench.assert_never("TracksSaved");
}

#[test]
fn a_subtitle_of_the_servers_in_the_place_of_captions_shows_them_off_first() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.world.pick = Pick::AskServerCaptionsOff;
    subtitle(&mut bench, 3);
    bench.assert_order(&["controls ShowTracks", "ask plan tracks 10 None Some(3)"]);
}

#[test]
fn captions_that_are_found_reach_the_menus() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.world.finds_captions = true;
    bench.pass(100);
    assert!(bench.did("controls ShowTracks"));
}

#[test]
fn the_debug_server_hears_what_became_of_an_audio_track() {
    let mut bench = original();
    assert_eq!(
        bench.flow.describe_audio_tracks().unwrap(),
        "0 eng aac 2 current\n1 jpn ac3 6\n"
    );
    bench.debug(Command::PickAudio(1));
    assert!(bench.did("reply 200 OK 1 jpn ac3 6 local\n"));
    bench.debug(Command::PickAudio(1));
    assert!(bench.did("reply 200 OK 1 jpn ac3 6 unchanged\n"));
    bench.debug(Command::PickAudio(2));
    assert!(bench.did("reply 400 Bad Request ordinal out of range (0..1)\n"));
    bench.hold("film seek").ask(Request::SeekTo(900.0));
    bench.debug(Command::PickAudio(0));
    assert!(bench.did("reply 200 OK 0 eng aac 2 refused\n"));

    let mut bench = Bench::default();
    bench.debug(Command::PickAudio(1));
    assert!(bench.did("reply 409 Conflict no active playback\n"));
}

#[test]
fn the_debug_server_picks_captions_that_were_found() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.debug(Command::PickCaptions(Some(1)));
    let body =
        "reply 409 Conflict no closed captions found on cc1 of this playback yet\nCaptions: ";
    assert!(bench.did(body));
    bench.world.captions.found = 1;
    bench.world.pick = Pick::CaptionsOn;
    bench.debug(Command::PickCaptions(Some(1)));
    assert!(bench.did("reply 200 OK Captions: film=route=ffmpeg codec=unknown\n"));
    let mut bench = Bench::default();
    bench.send(Event::Back);
    bench.debug(Command::PickCaptions(None));
    assert!(bench.did("reply 409 Conflict no active player pipeline\n"));
}
