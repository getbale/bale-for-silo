//! The viewer's picks of tracks: when they are remembered, and that nothing else is.

use serde_json::{Value, json};

use super::new_plans::*;
use super::player::*;
use super::samples;
use crate::catalog::title::Title;
use crate::test_http::TestServer;

fn title(kind: &str, series: Option<&str>) -> Title {
    let file = json!({ "file_id": "42",
        "audio_tracks": [{ "language": "eng", "codec": "aac" }, { "language": "jpn", "codec": "ac3" },
            { "language": "fre", "codec": "ac3" }],
        "subtitle_tracks": [{ "index": 3, "language": "eng", "codec": "subrip" }, { "index": 4, "language": "ger", "codec": "ass" }] });
    let title =
        json!({ "content_id": "watched", "type": kind, "series_id": series, "versions": [file] });
    Title::read(title.to_string().as_bytes(), "https://s").unwrap()
}

fn episode() -> Title {
    title("episode", Some("show"))
}

fn plan(id: &str, audio: i32, subtitle: Option<i32>) -> Value {
    let mut plan = samples::plan(id);
    let named =
        |kind: &str, index: i32| json!({ "id": format!("file:42:{kind}:{index}"), "index": index });
    plan["selected_tracks"] = json!({ "audio": named("audio", audio), "subtitle": subtitle.map(|index| named("subtitle", index)) });
    plan["subtitle"] = json!({ "mode": "burn_in", "inventory": [
        { "track_id": "file:42:subtitle:0", "combined_index": 0, "source": "embedded", "stream_index": 3 },
        { "track_id": "file:42:subtitle:1", "combined_index": 1, "source": "embedded", "stream_index": 4 }] });
    plan
}

/// A play that goes on with each of these plans in turn.
struct Watched {
    player: Player,
    attempt: u64,
    _server: TestServer,
}

impl Watched {
    fn with(plans: impl IntoIterator<Item = Value>) -> Self {
        let server = planning(plans.into_iter().map(planned).collect());
        let (player, attempt) = play(&server);
        Watched {
            player,
            attempt,
            _server: server,
        }
    }

    fn goes_on(&self) {
        let number = self.player.ask(wanted(self.attempt, "seek", json!({})));
        self.player.answer(number).unwrap();
        self.tell("take_plan", json!({ "answer": number }));
    }

    fn picks(&self, kind: &str, index: i32) -> (u64, bool) {
        let picked = self.tell("picks_track", json!({ "kind": kind, "index": index }));
        let is_playing = picked["is_playing"].as_bool().unwrap();
        (picked["pick"].as_u64().unwrap(), is_playing)
    }

    fn refuses(&self, pick: u64) {
        self.tell("refuses_track", json!({ "pick": pick }));
    }

    fn tell(&self, note: &str, more: Value) -> Value {
        let mut question = json!({ "ask": note, "attempt": self.attempt });
        for (name, value) in more.as_object().unwrap() {
            question[name] = value.clone();
        }
        self.player.run(question).unwrap()
    }

    /// The tracks that are remembered now, as kind and index.
    fn remembered(&self) -> Vec<(String, i64)> {
        let played = self.player.played_tracks(self.attempt, &episode());
        let played = played.as_array().unwrap().iter();
        let index = |played: &Value| {
            let kind = played["kind"].as_str().unwrap();
            assert_eq!(played["write"]["owner_id"], "show");
            let index = &played["write"]["body"][format!("{kind}_track_index")];
            (kind.to_owned(), index.as_i64().unwrap())
        };
        played.map(index).collect()
    }
}

fn audio(index: i64) -> (String, i64) {
    ("audio".to_owned(), index)
}

fn subtitle(index: i64) -> (String, i64) {
    ("subtitle".to_owned(), index)
}

#[test]
fn a_pick_is_remembered_once_a_plan_plays_it() {
    let play = Watched::with([plan("other", 0, None), plan("picked", 2, None)]);
    assert!(!play.picks("audio", 2).1);
    assert_eq!(play.remembered(), []);
    play.goes_on();
    assert_eq!(play.remembered(), [], "the server chose another track");
    play.goes_on();
    assert_eq!(play.remembered(), [audio(2)]);
    assert_eq!(play.remembered(), [], "once");
}

#[test]
fn what_plays_already_is_remembered_at_once() {
    let play = Watched::with([plan("a", 1, Some(0))]);
    play.goes_on();
    assert!(play.picks("audio", 1).1);
    assert_eq!(play.remembered(), [audio(1)]);
    assert!(play.picks("subtitle", 0).1);
    assert_eq!(play.remembered(), [subtitle(0)]);
    assert!(!play.picks("subtitle", -1).1);
}

/// The picture has the subtitle in it: that plays the pick as well.
#[test]
fn off_and_a_burnt_in_subtitle_are_choices_too() {
    let play = Watched::with([plan("burnt", 1, Some(1)), plan("off", 1, None)]);
    play.picks("subtitle", 1);
    play.goes_on();
    assert_eq!(play.remembered(), [subtitle(1)]);
    play.picks("subtitle", -1);
    play.goes_on();
    assert_eq!(play.remembered(), [subtitle(-1)]);
}

#[test]
fn nothing_that_the_viewer_didnt_pick_is_remembered() {
    let play = Watched::with([plan("a", 2, Some(1)), plan("b", 1, Some(0))]);
    play.goes_on();
    assert_eq!(play.remembered(), []);
    play.picks("audio", 1);
    play.goes_on();
    assert_eq!(play.remembered(), [audio(1)]);
}

#[test]
fn a_refused_change_drops_its_own_pick_and_no_other() {
    let play = Watched::with([plan("a", 2, Some(1))]);
    play.picks("audio", 2);
    let (refused, _) = play.picks("subtitle", 1);
    play.refuses(refused);
    play.goes_on();
    assert_eq!(play.remembered(), [audio(2)]);

    let play = Watched::with([plan("a", 1, Some(1))]);
    let (older, _) = play.picks("subtitle", 1);
    play.picks("subtitle", 1);
    play.refuses(older);
    play.goes_on();
    assert_eq!(play.remembered(), [subtitle(1)], "the newer pick stays");
}

#[test]
fn a_newer_pick_takes_the_place_of_one_of_its_kind() {
    let play = Watched::with([
        plan("a", 0, Some(0)),
        plan("b", 0, Some(1)),
        plan("c", 2, Some(1)),
    ]);
    play.picks("subtitle", 0);
    play.picks("audio", 2);
    play.picks("subtitle", 1);
    play.goes_on();
    assert_eq!(play.remembered(), []);
    play.goes_on();
    assert_eq!(play.remembered(), [subtitle(1)]);
    play.goes_on();
    assert_eq!(play.remembered(), [audio(2)]);
}

/// The server hears of such a switch later, or never.
#[test]
fn a_track_that_the_player_switched_to_itself_plays() {
    let play = Watched::with([]);
    play.picks("audio", 2);
    play.tell("switched_audio", json!({ "audio": 2 }));
    assert_eq!(play.remembered(), [audio(2)]);
}

/// An episode's own name would be a choice that no other episode finds.
#[test]
fn a_pick_that_nothing_remembers_waits_no_longer() {
    let play = Watched::with([]);
    play.picks("audio", 2);
    play.tell("switched_audio", json!({ "audio": 2 }));
    let orphan = title("episode", Some(" "));
    let played = play.player.played_tracks(play.attempt, &orphan);
    assert_eq!(played, json!([{ "kind": "audio", "write": null }]));
    assert_eq!(play.remembered(), []);
}

#[test]
fn another_play_begins_without_picks_and_one_that_is_over_has_none() {
    let play = Watched::with([]);
    play.picks("audio", 2);
    play.tell("switched_audio", json!({ "audio": 2 }));
    play.tell("forget", json!({}));
    assert_eq!(play.remembered(), []);
    let film = title("movie", None);
    assert_eq!(film.played().owner_id.as_deref(), Some("watched"));
}
