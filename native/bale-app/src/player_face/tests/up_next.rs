//! Up Next. The rules of the card are bale-core's playback_up_next.rs.

use bale_core::api::ApiError;
use bale_core::catalog::address::Resolver;
use bale_core::catalog::episodes::{Episode, episodes};
use bale_core::catalog::wire;
use bale_core::title_choice::AutoSettings;
use bale_core::viewer_settings::NextEpisodeMode;
use serde_json::{Value, json};

use super::visit::*;
use crate::player_face::PlayerFace;
use crate::player_face::calls::{Answer, Call, NextEpisode};
use crate::player_face::facts::{Facts, Media};

pub fn next_episode(season: i64, more: Value) -> Episode {
    let mut item = json!({ "content_id": "e-next", "title": "What follows", "season_number": season,
        "episode_number": 5, "still_url": "/still.jpg" });
    let more = more.as_object().unwrap().clone();
    item.as_object_mut().unwrap().extend(more);
    let list = json!({ "items": [item] }).to_string();
    let list = wire::read(list.as_bytes()).unwrap();
    episodes(list, season, &Resolver::new(SERVER)).remove(0)
}

/// An episode plays, and the next one is known.
fn with_next(values: &[(&str, Value)]) -> Visit {
    let mut visit = Visit::plays_with(opened(&episode()), values);
    visit.at(100.0);
    answer_next(&mut visit, Some(next_episode(1, json!({}))));
    visit.at(101.0);
    visit
}

pub fn answer_next(visit: &mut Visit, next: Option<Episode>) {
    let mut calls = visit.calls.iter();
    let place = calls.position(|call| matches!(call, Call::NextEpisode(_)));
    let call = visit
        .calls
        .remove(place.expect("the next episode is asked for"));
    visit.calls.clear();
    visit.with(|face, now| face.answered(call, Ok(Answer::NextEpisode(next)), now));
    visit.take();
}

/// The card's time as it shows.
fn countdown(visit: &Visit) -> Option<&str> {
    let texts = visit.screen.texts();
    texts.into_iter().find(|text| text.starts_with("Starts in"))
}

#[test]
fn the_next_episode_and_the_settings_are_asked_for_once_the_film_plays() {
    let mut visit = Visit::of(opened(&episode()), settings(&[]));
    visit.set(Facts::STARTED, false);
    visit.start(1, &plan());
    visit.wait(100);
    let up_next = |call: &Call| matches!(call, Call::NextEpisode(_) | Call::ReadSettings { .. });
    assert!(!visit.calls.iter().any(up_next));
    visit.set(Facts::STARTED, true);
    visit.wait(100);
    let asked: Vec<Call> = visit
        .calls
        .iter()
        .filter(|call| up_next(call))
        .cloned()
        .collect();
    let next = NextEpisode {
        attempt: 1,
        series: "show".to_owned(),
        season: 1,
        episode: 4,
        id: "e1-4".to_owned(),
        library: Some("9".to_owned()),
    };
    let read = Call::ReadSettings {
        attempt: 1,
        viewer: 0,
    };
    assert_eq!(asked, [Call::NextEpisode(next), read]);
    // Not again, also not for another attempt.
    visit.calls.clear();
    visit.start(2, &plan());
    visit.wait(100);
    assert!(!visit.calls.iter().any(up_next));
}

#[test]
fn a_film_has_no_next_one() {
    let mut visit = Visit::plays(&film());
    visit.wait(100);
    let asks = visit
        .calls
        .iter()
        .any(|call| matches!(call, Call::NextEpisode(_)));
    assert!(!asks);
    visit.with(PlayerFace::film_ends);
    assert_eq!(visit.take_deeds(), ["leave"]);
}

#[test]
fn the_card_rises_before_the_end_and_its_countdown_plays_the_next_one() {
    let mut visit = with_next(&[("next_up_prompt_seconds", json!(20))]);
    visit.at(979.0);
    assert!(visit.screen.overlay.iter().all(Vec::is_empty));
    visit.at(980.5);
    assert_eq!(visit.take_deeds(), ["log up next shown"]);
    assert_eq!(
        visit.screen.texts(),
        [
            "UP NEXT",
            "S01E05 · What follows",
            "Starts in 20",
            "Play Next Up",
            "Hide"
        ]
    );
    assert_eq!(visit.said(), "Play Next Up");
    assert_eq!(visit.picture(Some("/still")), "https://s.example/still.jpg");
    visit.at(990.0);
    assert_eq!(countdown(&visit), Some("Starts in 10"));
    // It ends with the film.
    visit.at(1000.0);
    assert!(visit.take_deeds().is_empty());
    visit.with(PlayerFace::film_ends);
    assert_eq!(visit.take_deeds(), ["log up next advance", "begin start"]);
}

#[test]
fn a_seek_past_that_point_doesnt_raise_it() {
    let mut visit = with_next(&[]);
    visit.set(Facts::SEEKING, true);
    visit.at(980.0);
    visit.set(Facts::SEEKING, false);
    visit.at(981.0);
    assert!(visit.take_deeds().is_empty());
}

#[test]
fn the_card_takes_the_controls_down() {
    let mut visit = with_next(&[]);
    visit.tap(ENTER);
    visit.at(971.0);
    assert!(!visit.screen.are_controls_shown);
    assert_eq!(visit.said(), "Play Next Up");
}

#[test]
fn its_buttons_play_and_hide() {
    let mut visit = with_next(&[]);
    visit.at(971.0);
    visit.take();
    visit.tap(RIGHT);
    assert_eq!(visit.said(), "Hide");
    visit.tap(LEFT);
    assert_eq!(visit.said(), "Play Next Up");
    // Up and Down are nobody's.
    assert!(!visit.key(UP, true, true));
    visit.tap(RIGHT);
    visit.tap(ENTER);
    assert!(visit.screen.texts().is_empty());
    assert!(visit.take_deeds().is_empty());
    // Hidden, nothing plays by itself at the end.
    visit.at(1000.0);
    visit.with(PlayerFace::film_ends);
    assert_eq!(visit.take_deeds(), ["leave"]);

    let mut visit = with_next(&[]);
    visit.at(971.0);
    visit.back();
    assert!(visit.screen.texts().is_empty());
    assert!(!visit.take_deeds().contains(&"leave".to_owned()));

    let mut visit = with_next(&[]);
    visit.at(971.0);
    visit.take();
    visit.tap(ENTER);
    assert_eq!(visit.take_deeds(), ["log up next advance", "begin start"]);
}

#[test]
fn ask_waits_for_the_viewer() {
    let mut visit = with_next(&[("auto_play_next", json!(false))]);
    visit.at(971.0);
    assert_eq!(countdown(&visit), None);
    visit.take();
    visit.at(1000.0);
    visit.with(PlayerFace::film_ends);
    visit.wait(60_000);
    assert_eq!(visit.take_deeds(), ["log up next shown"]);
    // One that came at the end has nothing behind it: Back leaves, and so does Hide.
    visit.back();
    assert_eq!(visit.take_deeds(), ["leave"]);
}

#[test]
fn at_the_end_a_card_counts_ten_seconds() {
    let mut visit = with_next(&[("next_up_prompt_seconds", json!(0))]);
    visit.at(999.9);
    visit.with(PlayerFace::film_ends);
    assert_eq!(visit.take_deeds(), ["log up next shown"]);
    assert_eq!(countdown(&visit), Some("Starts in 10"));
    visit.wait(4000);
    assert_eq!(countdown(&visit), Some("Starts in 6"));
    visit.tap(RIGHT);
    visit.tap(ENTER);
    assert_eq!(visit.take_deeds(), ["leave"]);
}

#[test]
fn with_next_episode_off_the_player_closes() {
    let mut visit = with_next(&[("next_up_enabled", json!(false))]);
    visit.at(971.0);
    assert!(visit.screen.texts().is_empty());
    visit.with(PlayerFace::film_ends);
    assert_eq!(visit.take_deeds(), ["leave"]);
}

#[test]
fn settings_that_are_read_while_the_card_is_up_count_for_it() {
    let mut visit = with_next(&[]);
    visit.at(971.0);
    visit.take();
    let read = || Call::ReadSettings {
        attempt: 1,
        viewer: 0,
    };
    change_settings(&visit.settings, &[("auto_play_next", json!(false))]);
    visit.with(|face, now| face.answered(read(), Ok(Answer::Settings), now));
    assert_eq!(countdown(&visit), None);
    assert!(visit.screen.shows("UP NEXT"));
    change_settings(&visit.settings, &[("next_up_enabled", json!(false))]);
    visit.with(|face, now| face.answered(read(), Ok(Answer::Settings), now));
    assert!(visit.screen.texts().is_empty());
}

#[test]
fn the_controls_have_a_button_for_it() {
    let mut visit = with_next(&[]);
    visit.tap(ENTER);
    let button = visit.button("up-next").unwrap();
    assert_eq!(
        (button.name.as_str(), button.label.as_str()),
        ("Up Next", "Up next")
    );
    visit.tap(RIGHT);
    visit.tap(RIGHT);
    visit.take();
    visit.tap(ENTER);
    assert_eq!(
        visit.take_deeds(),
        ["log up next requested", "log up next shown"]
    );
    // One that was asked for doesn't count down before the end.
    assert_eq!(countdown(&visit), None);
    visit.at(980.0);
    assert_eq!(countdown(&visit), None);
    // There is no button for one that is up.
    assert!(visit.button("up-next").is_none());
}

#[test]
fn an_answer_for_an_earlier_attempt_is_dropped() {
    let mut visit = Visit::plays(&episode());
    visit.at(100.0);
    visit.start(2, &plan());
    answer_next(&mut visit, Some(next_episode(1, json!({}))));
    visit.tap(ENTER);
    assert!(visit.button("up-next").is_none());
}

fn advanced(visit: &mut Visit, title: Value, auto: AutoSettings) {
    visit.with(PlayerFace::film_ends);
    visit.wait(10_000);
    let call = visit.answer(Ok(Answer::NextTitle(super::visit::title(&title))));
    assert_eq!(
        call,
        Call::NextTitle {
            advance: 1,
            id: "e-next".to_owned(),
            library: Some("9".to_owned())
        }
    );
    visit.answer(Ok(Answer::Auto(auto)));
}

#[test]
fn the_next_one_starts_with_its_title_and_tracks() {
    let mut visit = with_next(&[]);
    visit.calls.clear();
    visit.at(999.9);
    visit.take();
    let next = json!({ "content_id": "e-next", "type": "episode", "title": "What follows" });
    advanced(&mut visit, next, AutoSettings::default());
    let asked = visit.take_deeds();
    assert_eq!(
        asked,
        [
            "log up next advance",
            "begin start",
            "log up next subtitle=unresolved",
            "play next"
        ]
    );
    let next = visit.next_play.unwrap();
    assert_eq!(next.title.content_id, "e-next");
    assert_eq!(next.episode_number_end, None);
    // The card went before the next player comes.
    assert!(visit.screen.texts().is_empty());
}

#[test]
fn a_file_of_two_episodes_takes_the_second_along() {
    let mut visit = Visit::plays(&episode());
    visit.at(100.0);
    answer_next(
        &mut visit,
        Some(next_episode(1, json!({ "episode_number_end": 6 }))),
    );
    visit.at(101.0);
    visit.at(971.0);
    assert!(visit.screen.shows("S01E05–E06 · What follows"));
    visit.calls.clear();
    let next = json!({ "content_id": "e-next", "type": "episode", "title": "What follows" });
    advanced(&mut visit, next, AutoSettings::default());
    assert_eq!(visit.next_play.unwrap().episode_number_end, Some(6));
}

#[test]
fn it_is_asked_for_once_while_it_is_on_its_way() {
    let mut visit = with_next(&[]);
    visit.at(971.0);
    visit.calls.clear();
    visit.tap(ENTER);
    visit.take();
    visit.tap(ENTER);
    visit.at(1000.0);
    // The film's end must not leave in its place.
    visit.with(PlayerFace::film_ends);
    assert!(visit.take_deeds().is_empty());
    assert_eq!(visit.calls.len(), 1);
}

#[test]
fn a_title_that_cant_be_read_goes_back() {
    let mut visit = with_next(&[]);
    visit.at(971.0);
    visit.calls.clear();
    visit.tap(ENTER);
    visit.take();
    visit.answer(Err(ApiError::Unreadable));
    assert_eq!(visit.take_deeds(), ["give up"]);
}

#[test]
fn settings_that_cant_be_read_leave_the_consoles_own() {
    let mut visit = with_next(&[]);
    visit.at(971.0);
    visit.calls.clear();
    visit.tap(ENTER);
    let next = json!({ "content_id": "e-next", "type": "episode", "title": "What follows" });
    visit.answer(Ok(Answer::NextTitle(title(&next))));
    visit.take();
    visit.answer(Err(ApiError::Unreadable));
    assert_eq!(visit.take_deeds().last().unwrap(), "play next");
}

#[test]
fn nothing_starts_once_the_viewer_left_the_app() {
    let mut visit = with_next(&[]);
    visit.at(971.0);
    visit.calls.clear();
    visit.tap(ENTER);
    visit.set(Facts::SUSPENDED, true);
    let next = json!({ "content_id": "e-next", "type": "episode", "title": "What follows" });
    visit.answer(Ok(Answer::NextTitle(title(&next))));
    visit.answer(Ok(Answer::Auto(AutoSettings::default())));
    assert!(visit.next_play.is_none());
}

#[test]
fn what_auto_starts_with_is_asked_with_the_known_language() {
    let mut visit = with_next(&[("audio_language", json!("ja"))]);
    visit.at(971.0);
    visit.calls.clear();
    visit.tap(ENTER);
    let next = json!({ "content_id": "e-next", "type": "episode", "title": "What follows" });
    visit.answer(Ok(Answer::NextTitle(title(&next))));
    let auto = Call::Auto {
        advance: 1,
        audio_language: Some("ja".to_owned()),
    };
    assert_eq!(visit.calls, [auto]);
}

fn next_title() -> Answer {
    let next = json!({ "content_id": "e-next", "type": "episode", "title": "What follows" });
    Answer::NextTitle(title(&next))
}

/// The viewer chose the next one, and it is on its way.
fn chosen() -> Visit {
    let mut visit = with_next(&[]);
    visit.at(971.0);
    visit.calls.clear();
    visit.tap(ENTER);
    visit.take();
    visit
}

/// While its title is read, and while its tracks are.
const ON_ITS_WAY: [fn(&mut Visit); 2] = [
    |_| {},
    |visit| {
        visit.answer(Ok(next_title()));
    },
];

#[test]
fn back_while_the_next_one_is_on_its_way_stops_it() {
    for goes_on in ON_ITS_WAY {
        let mut visit = chosen();
        goes_on(&mut visit);
        visit.take();
        visit.back();
        assert_eq!(visit.take_deeds(), ["log up next stopped", "drop start"]);
        assert!(visit.screen.texts().is_empty());
        // The answers come too late, and this one plays on.
        while !visit.calls.is_empty() {
            let is_title = matches!(visit.calls[0], Call::NextTitle { .. });
            visit.answer(Ok(if is_title {
                next_title()
            } else {
                Answer::Auto(AutoSettings::default())
            }));
        }
        assert!(visit.take_deeds().is_empty() && visit.next_play.is_none());
        visit.tap(ENTER);
        assert!(visit.screen.are_controls_shown);
        // As after Hide nothing plays by itself at the end.
        visit.at(1000.0);
        visit.with(PlayerFace::film_ends);
        assert_eq!(visit.take_deeds(), ["leave"]);
    }
}

#[test]
fn so_does_back_after_the_countdown() {
    let mut visit = with_next(&[]);
    visit.at(971.0);
    visit.at(1000.0);
    visit.take();
    visit.with(PlayerFace::film_ends);
    assert_eq!(visit.take_deeds(), ["log up next advance", "begin start"]);
    // The episode has ended: nothing is left to play on.
    visit.back();
    let stopped = ["log up next stopped", "drop start", "leave"];
    assert_eq!(visit.take_deeds(), stopped);

    // It ended while the next one was on its way.
    let mut visit = chosen();
    visit.at(1000.0);
    visit.with(PlayerFace::film_ends);
    visit.back();
    assert_eq!(visit.take_deeds(), stopped);

    // The viewer has gone back into it since.
    let mut visit = chosen();
    visit.at(1000.0);
    visit.with(PlayerFace::film_ends);
    visit.tap(LEFT_TRIGGER);
    visit.take();
    visit.back();
    assert_eq!(visit.take_deeds(), stopped[..2]);
}

#[test]
fn a_second_back_and_hide_do_what_they_always_do() {
    let mut visit = chosen();
    visit.back();
    visit.take();
    visit.back();
    assert_eq!(visit.take_deeds(), ["leave"]);

    // Hide is still there while the next one is read.
    let mut visit = chosen();
    visit.tap(RIGHT);
    visit.tap(ENTER);
    assert_eq!(visit.take_deeds(), ["log up next stopped", "drop start"]);
}

#[test]
fn a_shelf_over_the_card_goes_with_the_same_back() {
    let mut visit = chosen();
    visit.tap(PAD_MENU);
    visit.take();
    visit.back();
    assert_eq!(visit.take_deeds(), ["log up next stopped", "drop start"]);
    assert!(!visit.face.shows_figures() && visit.screen.are_controls_shown);
}

#[test]
fn a_failure_that_comes_after_back_closes_nothing() {
    let mut visit = chosen();
    visit.back();
    visit.take();
    visit.answer(Err(ApiError::Unreadable));
    assert!(visit.take_deeds().is_empty());
}

#[test]
fn one_that_was_stopped_can_be_chosen_again() {
    let mut visit = chosen();
    visit.back();
    visit.tap(ENTER);
    assert!(visit.button("up-next").is_some());
    visit.tap(RIGHT);
    visit.tap(RIGHT);
    visit.tap(ENTER);
    visit.take();
    visit.tap(ENTER);
    assert_eq!(visit.take_deeds(), ["log up next advance", "begin start"]);
    // The first choice's title comes to nothing, also when it couldn't be read.
    visit.answer(Err(ApiError::Unreadable));
    assert!(visit.take_deeds().is_empty());
    visit.answer(Ok(next_title()));
    visit.answer(Ok(Answer::Auto(AutoSettings::default())));
    assert_eq!(visit.take_deeds().last().unwrap(), "play next");
}

/// The page behind hears of it if the viewer goes back at the last moment.
#[test]
fn the_next_one_takes_along_what_the_page_behind_goes_on_with() {
    let mut visit = chosen();
    visit.answer(Ok(next_title()));
    visit.answer(Ok(Answer::Auto(AutoSettings::default())));
    let played = visit.next_play.take().unwrap().played.unwrap();
    assert_eq!(played.episode_id, "e-next");
}

/// The question for the next episode that waits the longest gets this answer.
fn tell_next(visit: &mut Visit, next: Result<Option<Episode>, ApiError>) {
    let is_question = |call: &Call| matches!(call, Call::NextEpisode(_));
    let place = visit.calls.iter().position(is_question);
    let call = visit.calls.remove(place.expect("it is asked for"));
    visit.with(|face, now| face.answered(call, next.map(Answer::NextEpisode), now));
}

fn questions(visit: &Visit) -> usize {
    let is_question = |call: &&Call| matches!(call, Call::NextEpisode(_));
    visit.calls.iter().filter(is_question).count()
}

const WAITS: &str = "log up next not known at the end; waiting";

/// The question for the next one is under way as the episode ends.
fn ended_too_soon(values: &[(&str, Value)]) -> Visit {
    let mut visit = Visit::plays_with(opened(&episode()), values);
    visit.at(1000.0);
    assert_eq!(questions(&visit), 1);
    visit.take();
    visit.with(PlayerFace::film_ends);
    visit
}

#[test]
fn an_episode_that_ends_before_the_next_one_is_known_waits_for_it() {
    for (plays, count) in [(true, Some("Starts in 10")), (false, None)] {
        let mut visit = ended_too_soon(&[("auto_play_next", json!(plays))]);
        assert_eq!(visit.take_deeds(), [WAITS]);
        visit.wait(100);
        visit.wait(500);
        assert!(visit.face.start.waits && visit.screen.texts().is_empty());
        visit.wait(2_000);
        assert!(visit.take_deeds().is_empty());
        // From here on it is an end like any other.
        tell_next(&mut visit, Ok(Some(next_episode(1, json!({})))));
        assert_eq!(visit.take_deeds(), ["log up next shown"]);
        assert_eq!(countdown(&visit), count);
        visit.wait(100);
        assert!(!visit.face.start.waits);
        visit.wait(9_900);
        let deeds = visit.take_deeds();
        assert_eq!(deeds.contains(&"begin start".to_owned()), plays);
        assert!(!deeds.contains(&"leave".to_owned()));
    }
}

#[test]
fn it_closes_when_there_is_none_or_nothing_comes_for_five_seconds() {
    let mut visit = ended_too_soon(&[]);
    visit.take();
    tell_next(&mut visit, Ok(None));
    assert_eq!(visit.take_deeds(), ["leave"]);

    let mut visit = ended_too_soon(&[]);
    visit.wait(3_000);
    // Told once more, the time doesn't begin anew.
    visit.with(PlayerFace::film_ends);
    visit.wait(1_999);
    assert_eq!(visit.take_deeds(), [WAITS]);
    visit.wait(1);
    assert_eq!(visit.take_deeds(), ["leave"]);
    tell_next(&mut visit, Ok(Some(next_episode(1, json!({})))));
    visit.wait(5_000);
    assert!(visit.take_deeds().is_empty());
}

#[test]
fn a_question_that_failed_is_asked_once_more_at_the_end() {
    let next = || Ok(Some(next_episode(1, json!({}))));
    let failed = || {
        let mut visit = Visit::plays(&episode());
        visit.at(100.0);
        tell_next(&mut visit, Err(ApiError::Unreadable));
        // Nothing asks while it plays.
        visit.at(1000.0);
        assert_eq!(questions(&visit), 0);
        visit.take();
        visit.with(PlayerFace::film_ends);
        assert_eq!(questions(&visit), 1);
        assert_eq!(visit.take_deeds(), [WAITS]);
        visit
    };
    let mut visit = failed();
    tell_next(&mut visit, next());
    assert_eq!(visit.take_deeds(), ["log up next shown"]);

    let mut visit = failed();
    tell_next(&mut visit, Err(ApiError::Unreadable));
    assert_eq!(
        (questions(&visit), visit.take_deeds()),
        (0, vec!["leave".to_owned()])
    );

    // It fails while the episode waits for it.
    let mut visit = ended_too_soon(&[]);
    visit.take();
    tell_next(&mut visit, Err(ApiError::Unreadable));
    assert!(questions(&visit) == 1 && visit.take_deeds().is_empty());
    tell_next(&mut visit, next());
    assert_eq!(visit.take_deeds(), ["log up next shown"]);

    // One that came for an earlier attempt was dropped.
    let mut visit = Visit::plays(&episode());
    visit.at(100.0);
    visit.start(2, &plan());
    tell_next(&mut visit, next());
    visit.with(PlayerFace::film_ends);
    tell_next(&mut visit, next());
    assert_eq!(visit.take_deeds().last().unwrap(), "log up next shown");
}

#[test]
fn an_episode_that_ends_at_once_asks_at_its_end() {
    let mut visit = Visit::plays(&episode());
    visit.with(PlayerFace::film_ends);
    assert_eq!(visit.take_deeds(), [WAITS]);
    tell_next(&mut visit, Ok(Some(next_episode(1, json!({})))));
    assert_eq!(visit.take_deeds(), ["log up next shown"]);
    // The tick after doesn't ask again.
    visit.wait(100);
    assert_eq!(questions(&visit), 0);
}

#[test]
fn an_end_that_nothing_can_follow_waits_for_nothing() {
    let leaves = |mut visit: Visit| {
        visit.take();
        visit.with(PlayerFace::film_ends);
        assert_eq!(visit.take_deeds(), ["leave"]);
    };
    leaves(ended_none());
    leaves(Visit::plays(&film()));
    let mut alone = episode();
    alone["series_id"] = Value::Null;
    leaves(Visit::plays(&alone));
    let off = [("next_up_enabled", json!(false))];
    leaves(Visit::plays_with(opened(&episode()), &off));
    let mut address = opened(&episode());
    address.is_debug_url = true;
    leaves(Visit::plays_with(address, &[]));
    // Nothing was ever on screen.
    let mut visit = Visit::plays(&episode());
    visit.set(Facts::STARTED, false);
    leaves(visit);
}

/// The server said that nothing follows.
fn ended_none() -> Visit {
    let mut visit = Visit::plays(&episode());
    visit.at(100.0);
    tell_next(&mut visit, Ok(None));
    visit
}

#[test]
fn back_leaves_at_once_while_an_ended_episode_waits() {
    let mut visit = ended_too_soon(&[]);
    visit.take();
    visit.back();
    assert_eq!(visit.take_deeds(), ["leave"]);
    let mut visit = ended_too_soon(&[]);
    visit.tap(PAD_MENU);
    visit.take();
    visit.back();
    assert_eq!(visit.take_deeds(), ["leave"]);
}

#[test]
fn a_seek_back_ends_the_wait_and_the_next_end_has_its_own() {
    let mut visit = ended_too_soon(&[]);
    visit.tap(LEFT_TRIGGER);
    visit.facts.skip_target = f64::NAN;
    visit.at(990.0);
    visit.wait(6_000);
    visit.take();
    visit.at(1000.0);
    visit.with(PlayerFace::film_ends);
    assert_eq!(visit.take_deeds(), [WAITS]);
    // One that didn't come from the controls.
    visit.at(500.0);
    visit.wait(6_000);
    assert!(visit.take_deeds().is_empty());
    tell_next(&mut visit, Ok(Some(next_episode(1, json!({})))));
    assert!(visit.take_deeds().is_empty());
}

#[test]
fn a_player_that_lets_go_of_the_place_at_the_end_still_closes() {
    let mut visit = ended_too_soon(&[]);
    visit.facts.media = Media::Paused;
    visit.at(0.0);
    visit.wait(4_900);
    assert_eq!(visit.take_deeds(), [WAITS, "leave"]);
}

#[test]
fn next_episode_that_is_turned_off_meanwhile_closes_the_player() {
    let mut visit = ended_too_soon(&[]);
    visit.take();
    change_settings(&visit.settings, &[("next_up_enabled", json!(false))]);
    let read = Call::ReadSettings {
        attempt: 1,
        viewer: 0,
    };
    visit.with(|face, now| face.answered(read, Ok(Answer::Settings), now));
    assert_eq!(visit.take_deeds(), ["leave"]);
}

fn returned(visit: &mut Visit) -> String {
    visit.take();
    visit.with(PlayerFace::record_return);
    visit.take().remove(0)
}

#[test]
fn the_series_goes_on_with_the_next_one_only_after_a_finish() {
    let this = "return show e1-4 season Some(1) finished None";
    let next = "return show e-next season Some(1) finished None";
    let mut visit = with_next(&[]);
    assert_eq!(returned(&mut visit), this);
    // Past nine tenths the server counts it as watched.
    visit.facts.position = 900.0;
    assert_eq!(returned(&mut visit), this);
    visit.facts.position = 901.0;
    assert_eq!(returned(&mut visit), next);
    visit.facts.duration = f64::NAN;
    assert_eq!(returned(&mut visit), this);

    // The credits count too, before the card and also with it.
    let mut visit = with_next(&[]);
    visit.facts.duration = 2000.0;
    visit.at(899.0);
    visit.at(900.5);
    assert_eq!(returned(&mut visit), next);

    let mut visit = with_next(&[]);
    visit.facts.position = 10.0;
    visit.with(PlayerFace::film_ends);
    assert_eq!(returned(&mut visit), next);
}

#[test]
fn a_finish_before_the_next_one_is_known_names_this_ones_number() {
    let finished = "return show e1-4 season Some(1) finished Some(4)";
    let mut visit = Visit::plays(&episode());
    visit.facts.position = 990.0;
    assert_eq!(returned(&mut visit), finished);
    // A special is no episode that the series goes on with.
    let mut visit = Visit::plays(&episode());
    visit.at(100.0);
    answer_next(&mut visit, Some(next_episode(0, json!({}))));
    visit.facts.position = 990.0;
    assert_eq!(returned(&mut visit), finished);
}

#[test]
fn what_has_no_series_leaves_nothing_for_one() {
    assert_eq!(returned(&mut Visit::plays(&film())), "return none");
    let mut orphan = episode();
    orphan["series_id"] = json!(" ");
    assert_eq!(returned(&mut Visit::plays(&orphan)), "return none");
}

#[test]
fn auto_play_that_is_switched_on_starts_the_cards_time() {
    let mut visit = with_next(&[("auto_play_next", json!(false))]);
    visit.at(971.0);
    assert_eq!(countdown(&visit), None);
    visit.with(|face, now| {
        face.enter(now, |face, cx| {
            face.apply_next_episode(NextEpisodeMode::AutoPlay, cx);
        })
        .1
    });
    assert_eq!(countdown(&visit), Some("Starts in 29"));
}

#[test]
fn a_still_for_an_earlier_card_is_dropped_and_a_known_one_kept() {
    let mut visit = with_next(&[]);
    visit.at(971.0);
    let early = visit.pictures.clone();
    visit.back();
    visit.tap(ENTER);
    visit.tap(RIGHT);
    visit.tap(RIGHT);
    visit.tap(ENTER);
    let has_still = |visit: &Visit| {
        let mut pieces = visit.screen.overlay.iter().flatten();
        pieces.any(|piece| matches!(piece, ui::overlay::Piece::Picture { .. }))
    };
    visit.picture(Some("/early"));
    assert!(!has_still(&visit));
    visit.picture(Some("/still"));
    assert!(has_still(&visit));
    assert_eq!(early.len(), 1);
}
