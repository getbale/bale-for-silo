//! The options of each choice panel, the checked one and the previews.

use super::super::choices::prompt_time;
use super::*;

/// The options of the row's panel, the set one in brackets.
fn options(visit: &mut Visit, category: &str, row: &str) -> Vec<String> {
    visit.select(category, row);
    let (data, _) = visit.screen.choice.as_ref().expect(row);
    assert_eq!(data.title, row);
    assert_eq!(data.hint, "Back closes without a change");
    let options = data.options.iter().enumerate();
    let options = options.map(|(index, option)| match data.selected == Some(index) {
        true => format!("[{option}]"),
        false => option.clone(),
    });
    let options = options.collect();
    visit.key(Action::Back);
    assert!(changes(visit).is_empty());
    options
}

const OF_THE_PROFILE: &str = "[Use profile setting]";

#[test]
fn playback() {
    let mut visit = open(Library::new());
    let mut options = |row| options(&mut visit, "Playback", row);
    assert_eq!(
        options("Buffering quality"),
        [OF_THE_PROFILE, "Never", "Ask first", "Automatically"]
    );
    assert_eq!(options("Hardware decoding"), ["[On]", "4K Only"]);
    assert_eq!(
        options("SDR brightness"),
        [
            "[Default (100 nits)]",
            "80 nits",
            "120 nits",
            "150 nits",
            "200 nits",
            "250 nits",
            "300 nits"
        ]
    );
    assert_eq!(
        options("Next episode"),
        [OF_THE_PROFILE, "Auto-play", "Ask", "Off"]
    );
    assert_eq!(
        options("Next up prompt"),
        [
            OF_THE_PROFILE,
            "At end",
            "10 seconds before end",
            "30 seconds before end",
            "1 minute before end",
            "2 minutes before end"
        ]
    );
    assert_eq!(
        options("Skip intros"),
        [OF_THE_PROFILE, "Never", "Ask to skip", "Skip automatically"]
    );
    assert_eq!(options("Skip credits"), [OF_THE_PROFILE, "On", "Off"]);
}

#[test]
fn a_value_of_this_xbox_has_the_check() {
    let library = Library::new()
        .with(DEVICE, "auto_play_next", true)
        .with(DEVICE, "next_up_prompt_seconds", 45)
        .with(DEVICE, "auto_skip_credits", false);
    let mut visit = open(library);
    let mut options = |row| options(&mut visit, "Playback", row);
    let next_episode = ["Use profile setting", "[Auto-play]", "Ask", "Off"];
    assert_eq!(options("Next episode"), next_episode);
    let credits = ["Use profile setting", "On", "[Off]"];
    assert_eq!(options("Skip credits"), credits);
    // Set by another app, and none of the choices.
    let has_check = |option: &String| option.starts_with('[');
    assert!(!options("Next up prompt").iter().any(has_check));
}

#[test]
fn the_time_before_the_end_in_words() {
    for (seconds, words) in [
        (-5, "At end"),
        (1, "1 second before end"),
        (45, "45 seconds before end"),
        (90, "1 minute before end"),
        (120, "2 minutes before end"),
    ] {
        assert_eq!(prompt_time(seconds), words);
    }
}

#[test]
fn a_server_without_off_does_not_offer_it() {
    let mut library = Library::new();
    library.lacks = vec!["next_up_enabled"];
    let mut visit = open(library);
    let options = options(&mut visit, "Playback", "Next episode");
    assert_eq!(options, [OF_THE_PROFILE, "Auto-play", "Ask"]);
}

#[test]
fn profile_at_launch() {
    let xbox = OnThisXbox {
        opens_last_profile: false,
        ..xbox()
    };
    let mut visit = open_with(Library::new(), xbox);
    let options = options(&mut visit, "Account", "Profile at launch");
    assert_eq!(options, ["Automatic", "[Every Time]"]);
}

#[test]
fn audio_languages() {
    let mut visit = open(Library::new().with(DEVICE, "audio_language", "eng"));
    let choices = options(&mut visit, "Audio", "Audio language");
    assert_eq!(
        choices[..3],
        ["Profile setting", "Original language", "Arabic"]
    );
    assert_eq!(choices.len(), 48);
    assert!(choices.contains(&"[English]".to_owned()));

    let mut old = Library::new();
    old.revision = 34;
    let choices = options(&mut open(old), "Audio", "Audio language");
    assert_eq!(choices[..2], ["[Profile setting]", "Arabic"]);
}

#[test]
fn subtitles() {
    let mut visit = open(Library::new());
    let mut options = |row| options(&mut visit, "Subtitles", row);
    let modes = ["Off", "[Auto]", "Always"];
    assert_eq!(options("When to show subtitles"), modes);
    let languages = options("Subtitle language");
    assert_eq!(languages[..2], ["[None]", "Arabic"]);
    assert_eq!(languages.len(), 47);
    assert_eq!(
        options("Font size"),
        ["Small", "Medium", "[Large]", "X-Large", "XX-Large"]
    );
    assert_eq!(options("Font"), ["[Sans-serif]", "Serif", "Monospace"]);
    assert_eq!(
        options("Colour"),
        [
            "[White]", "Yellow", "Green", "Cyan", "Magenta", "Red", "Blue", "Gray", "Black"
        ]
    );
    let dark = ["[Black]", "Dark Gray", "Navy", "Dark Red", "Dark Green"];
    assert_eq!(options("Outline colour"), dark);
    assert_eq!(options("Background colour"), dark);
    assert_eq!(
        options("Background style"),
        ["No background", "[Box]", "Drop Shadow", "Outline"]
    );
    assert_eq!(options("Position"), ["[Bottom]", "Lower Third", "Top"]);
    let opacity = options("Opacity");
    assert_eq!((opacity.len(), opacity[0].as_str()), (20, "5%"));
    assert_eq!(opacity[19], "[100%]");
    let opacity = options("Background opacity");
    assert_eq!((opacity.len(), opacity[0].as_str()), (21, "0%"));
    assert_eq!(opacity[15], "[75%]");
}

#[test]
fn a_font_from_another_app_is_no_choice() {
    let look = json!({ "fontFamily": "Avenir" });
    let mut visit = open(Library::new().with("profile", "subtitle_appearance", look));
    let options = options(&mut visit, "Subtitles", "Font");
    assert_eq!(options, ["Sans-serif", "Serif", "Monospace"]);
}

#[test]
fn a_percentage_from_another_app_is_a_choice() {
    let look = json!({ "textOpacity": 42 });
    let mut visit = open(Library::new().with(PROFILE, "subtitle_appearance", look));
    let options = options(&mut visit, "Subtitles", "Opacity");
    assert_eq!(options[7..10], ["40%", "[42%]", "45%"]);
}

#[test]
fn only_the_looks_panels_have_previews() {
    let mut visit = open(Library::new());
    for (row, count) in [
        ("When to show subtitles", 0),
        ("Subtitle language", 0),
        ("Font size", 5),
        ("Position", 3),
        ("Background opacity", 21),
    ] {
        visit.select("Subtitles", row);
        let (data, _) = visit.screen.choice.as_ref().unwrap();
        assert_eq!(data.previews.len(), count, "{row}");
        let sample = if count > 0 {
            "Subtitles will look like this"
        } else {
            ""
        };
        assert_eq!(data.sample, sample);
        visit.key(Action::Back);
    }
    visit.select("Subtitles", "Font size");
    let (data, _) = visit.screen.choice.as_ref().unwrap();
    let sizes: Vec<f32> = data.previews.iter().map(|look| look.size).collect();
    assert_eq!(sizes, [11.15, 13.62, 17.34, 21.05, 25.39]);
}
