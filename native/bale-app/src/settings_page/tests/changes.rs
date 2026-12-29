//! What a choice stores on the server, and what the page says when the server doesn't take it.

use bale_core::api::{Api, Stop};
use bale_core::test_http::Request;
use bale_core::title_calls::TitleArguments;

use super::*;

/// Opens the row's panel and chooses an option.
fn pick(visit: &mut Visit, category: &str, row: &str, option: &str) {
    visit.select(category, row);
    visit.choose_option(option);
}

#[test]
fn a_choice_of_this_xbox_is_stored_for_it() {
    let mut visit = open(Library::new());
    for (row, option, change, shown) in [
        (
            "Next up prompt",
            "2 minutes before end",
            r#"PUT next_up_prompt_seconds profile_device {"value":120}"#,
            "2 minutes before end",
        ),
        (
            "Skip intros",
            "Never",
            r#"PUT intro_skip_mode profile_device {"value":"never"}"#,
            "Never",
        ),
        (
            "Skip credits",
            "Off",
            r#"PUT auto_skip_credits profile_device {"value":false}"#,
            "Off",
        ),
        (
            "Buffering quality",
            "Never",
            r#"PUT buffering_quality_mode profile_device {"value":"never"}"#,
            "Never",
        ),
    ] {
        pick(&mut visit, "Playback", row, option);
        assert_eq!(changes(&visit).pop().unwrap(), change);
        assert_eq!(value(&visit, "Playback", row), shown);
        assert_eq!(visit.on(), format!("{row}, {shown}"));
    }
    assert_eq!(changes(&visit).len(), 4);
}

#[test]
fn the_profiles_setting_removes_this_xboxs_and_reads_again() {
    let library = Library::new()
        .with(DEVICE, "intro_skip_mode", "never")
        .with(PROFILE, "intro_skip_mode", "always");
    let mut visit = open(library);
    let before = reads(&visit);
    pick(&mut visit, "Playback", "Skip intros", "Use profile setting");
    assert_eq!(changes(&visit), ["DELETE intro_skip_mode profile_device"]);
    assert_eq!(reads(&visit), before + 1);
    assert_eq!(
        value(&visit, "Playback", "Skip intros"),
        "Profile setting · Skip automatically"
    );
}

#[test]
fn next_episode_is_two_settings_of_the_server() {
    let mut visit = open(Library::new().with(PROFILE, "next_up_enabled", true));
    pick(&mut visit, "Playback", "Next episode", "Off");
    assert_eq!(
        changes(&visit),
        [
            r#"PUT next_up_enabled profile_device {"value":false}"#,
            r#"PUT auto_play_next profile_device {"value":false}"#
        ]
    );
    assert_eq!(value(&visit, "Playback", "Next episode"), "Off");
    assert!(visit.screen.row("Playback", "Next up prompt").locked);
}

#[test]
fn a_locked_row_does_nothing() {
    let mut visit = open(Library::new().with(DEVICE, "next_up_enabled", false));
    visit.select("Playback", "Next up prompt");
    assert!(visit.screen.choice.is_none());
    assert_eq!(visit.on(), "Next up prompt, 30 seconds before end");
}

#[test]
fn the_audio_language() {
    let mut visit = open(Library::new());
    let mut pick = |option, change, shown| {
        pick(&mut visit, "Audio", "Audio language", option);
        assert_eq!(changes(&visit).pop().unwrap(), change);
        assert_eq!(value(&visit, "Audio", "Audio language"), shown);
    };
    pick(
        "Japanese",
        r#"PUT audio_language profile_device {"value":"ja"}"#,
        "Japanese",
    );
    pick(
        "Original language",
        r#"PUT audio_language profile_device {"value":"x-silo-original"}"#,
        "Original language",
    );
    pick(
        "Use profile setting",
        "DELETE audio_language profile_device",
        "Profile setting",
    );
}

#[test]
fn the_profiles_subtitles() {
    let mut visit = open(Library::new());
    pick(&mut visit, "Subtitles", "When to show subtitles", "Off");
    pick(&mut visit, "Subtitles", "Subtitle language", "French");
    pick(&mut visit, "Subtitles", "Subtitle language", "None");
    visit.select("Subtitles", "Forced subtitles");
    assert_eq!(visit.on(), "Forced subtitles, Off");
    assert_eq!(
        changes(&visit),
        [
            r#"PUT subtitle_mode profile {"value":"off"}"#,
            r#"PUT subtitle_language profile {"value":"fr"}"#,
            "DELETE subtitle_language profile",
            r#"PUT show_forced_subtitles profile {"value":false}"#,
        ]
    );
}

#[test]
fn a_look_is_stored_whole_where_it_counts() {
    let mut visit = open(Library::new());
    pick(&mut visit, "Subtitles", "Font size", "Small");
    let stored = |visit: &Visit, scope| {
        let stored = visit.library().get(scope, "subtitle_appearance");
        stored.map(|look| (look["fontSize"].clone(), look["textOutline"].clone()))
    };
    let small = json!("small");
    assert_eq!(stored(&visit, PROFILE), Some((small.clone(), json!(false))));

    visit.select("Subtitles", "Keep look on this Xbox only");
    assert_eq!(visit.on(), "Keep look on this Xbox only, On");
    visit.select("Subtitles", "Outline");
    assert_eq!(visit.on(), "Outline, On");
    assert_eq!(stored(&visit, PROFILE), Some((small.clone(), json!(false))));
    assert_eq!(stored(&visit, DEVICE), Some((small, json!(true))));

    visit.select("Subtitles", "Keep look on this Xbox only");
    assert_eq!(stored(&visit, DEVICE), None);
    assert_eq!(value(&visit, "Subtitles", "Outline"), "Off");
}

#[test]
fn the_look_is_reset_after_a_question() {
    let look = json!({ "fontSize": "small", "position": "top" });
    let mut visit = open(Library::new().with(PROFILE, "subtitle_appearance", look));
    visit.select("Subtitles", "Reset look");
    assert_eq!(
        visit.asked.last(),
        Some(&crate::host::Request::Question {
            title: "Reset subtitle appearance?".to_owned(),
            text: "This restores every subtitle appearance option to its default.".to_owned(),
            scrolls: false,
            confirm: "Reset",
            alternative: None,
            other: "Cancel",
            first: crate::host::Button::Other,
        })
    );
    visit.answer_question(Told::Dismissed);
    assert!(changes(&visit).is_empty());
    visit.select("Subtitles", "Reset look");
    visit.answer_question(Told::Confirmed);
    assert_eq!(changes(&visit).len(), 1);
    assert_eq!(value(&visit, "Subtitles", "Font size"), "Large");
    assert_eq!(value(&visit, "Subtitles", "Position"), "Bottom");
    assert_eq!(visit.on(), "Reset look");
}

#[test]
fn what_the_server_does_not_take_is_said_until_it_takes_something() {
    let cases = [
        ("Playback", "Next episode", Some("Ask"), "Next episode"),
        (
            "Playback",
            "Next up prompt",
            Some("At end"),
            "Next up prompt",
        ),
        ("Playback", "Skip intros", Some("Never"), "Skip intros"),
        ("Playback", "Skip credits", Some("On"), "Skip credits"),
        (
            "Playback",
            "Buffering quality",
            Some("Never"),
            "Lower quality when buffering",
        ),
        ("Audio", "Audio language", Some("German"), "Audio language"),
        (
            "Subtitles",
            "When to show subtitles",
            Some("Off"),
            "the subtitle behavior",
        ),
        (
            "Subtitles",
            "Subtitle language",
            Some("German"),
            "the subtitle language",
        ),
        (
            "Subtitles",
            "Forced subtitles",
            None,
            "Show Forced Subtitles",
        ),
        (
            "Subtitles",
            "Font size",
            Some("Small"),
            "the subtitle appearance",
        ),
        ("Subtitles", "Outline", None, "the subtitle appearance"),
        (
            "Subtitles",
            "Keep look on this Xbox only",
            None,
            "Only on This Device",
        ),
    ];
    for (category, row, option, name) in cases {
        let mut visit = open(Library::new());
        let mut choose = |refuses| {
            visit.library().refuses_changes.set(refuses);
            visit.select(category, row);
            if let Some(option) = option {
                visit.choose_option(option);
            }
            visit.screen.lines(category).pop().unwrap()
        };
        let error = format!("> Bale couldn’t save {name} on the server. Try again.");
        assert_eq!(choose(true), error);
        assert_ne!(choose(false), error);
    }
}

#[test]
fn an_error_goes_when_the_page_is_opened_again() {
    let mut visit = open(Library::new());
    visit.library().refuses_changes.set(true);
    pick(&mut visit, "Audio", "Audio language", "German");
    assert_eq!(visit.screen.results("Audio").len(), 1);
    visit.leave();
    enter(&mut visit, xbox());
    assert!(visit.screen.results("Audio").is_empty());
}

#[test]
fn one_change_of_a_kind_at_a_time() {
    let mut visit = open(Library::new());
    visit.is_slow = true;
    pick(&mut visit, "Playback", "Skip intros", "Never");
    pick(&mut visit, "Playback", "Skip credits", "On");
    assert_eq!(visit.waiting.len(), 1);
    pick(&mut visit, "Playback", "Buffering quality", "Never");
    pick(&mut visit, "Audio", "Audio language", "German");
    visit.select("Subtitles", "Forced subtitles");
    visit.select("Subtitles", "Outline");
    assert_eq!(visit.waiting.len(), 4);
    visit.answer();
    pick(&mut visit, "Playback", "Skip credits", "On");
    assert_eq!(visit.waiting.len(), 4);
}

#[test]
fn a_read_on_its_way_ends_with_a_change_that_it_could_undo() {
    let waiting = |category, row, option: Option<&str>| {
        let mut visit = page_of(Library::new());
        visit.is_slow = true;
        enter(&mut visit, xbox());
        visit.select(category, row);
        if let Some(option) = option {
            visit.choose_option(option);
        }
        let reads = visit.waiting.iter().filter_map(page::Call::group);
        reads.collect::<Vec<_>>()
    };
    let (playback, subtitles) = (calls::PLAYBACK_READ, calls::SUBTITLES_READ);
    let episode = waiting("Playback", "Next episode", Some("Ask"));
    assert_eq!(episode, [subtitles]);
    let audio = waiting("Audio", "Audio language", Some("German"));
    assert_eq!(audio, [subtitles]);
    let forced = waiting("Subtitles", "Forced subtitles", None);
    assert_eq!(forced, [playback]);
    let intros = waiting("Playback", "Skip intros", Some("Never"));
    assert_eq!(intros, [playback, subtitles]);
}

#[test]
fn a_change_goes_on_when_the_page_leaves() {
    let mut visit = open(Library::new());
    visit.is_slow = true;
    pick(&mut visit, "Playback", "Skip intros", "Never");
    visit.leave();
    assert_eq!(visit.waiting.len(), 1);
    let asked = visit.asked.len();
    visit.answer();
    assert_eq!(visit.asked.len(), asked);
    visit.is_slow = false;
    enter(&mut visit, xbox());
    assert_eq!(value(&visit, "Playback", "Skip intros"), "Never");
    pick(&mut visit, "Playback", "Skip credits", "On");
    assert_eq!(changes(&visit).len(), 2);
}

/// As a page of the title does, which has it for a while.
fn read_title(visit: &Visit) {
    let api = Api {
        server: &visit.server.base,
        headers: &[],
        stop: &Stop::default(),
    };
    let film = TitleArguments::for_page("film".to_owned(), None);
    visit.memory.titles.title(api, &film).unwrap();
}

#[test]
fn a_change_that_chooses_tracks_forgets_the_titles() {
    let forgets = |category, row, option: Option<&str>, refuses| {
        let mut visit = open(Library::new());
        visit.library().refuses_changes.set(refuses);
        read_title(&visit);
        visit.select(category, row);
        if let Some(option) = option {
            visit.choose_option(option);
        }
        read_title(&visit);
        let is_title = |request: &Request| request.path().ends_with("/film");
        visit.server.count(is_title) == 2
    };
    assert!(forgets("Audio", "Audio language", Some("German"), false));
    assert!(forgets("Audio", "Audio language", Some("German"), true));
    assert!(forgets("Subtitles", "Forced subtitles", None, false));
    assert!(!forgets("Playback", "Skip intros", Some("Never"), false));
}
