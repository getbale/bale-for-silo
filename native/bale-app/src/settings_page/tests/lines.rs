//! The lines of each category, in each state.

use super::*;
use crate::host::DecodingMode;

#[test]
fn the_account() {
    let visit = open(Library::new());
    assert_eq!(
        visit.screen.lines("Account"),
        [
            "Server name and address: Living room · https://silo.example/",
            "Accounts:  ›",
            "Profile: Test ›",
            "Profile at launch: Automatic ›",
            "Sign out:  !",
        ]
    );
}

#[test]
fn the_viewers_name_is_the_profiles_else_the_accounts() {
    let name = |profile: Option<&str>, saved: Option<&str>, read: Option<&str>| {
        let mut visit = open_with(
            Library::new(),
            OnThisXbox {
                profile_name: profile.map(str::to_owned),
                saved_username: saved.map(str::to_owned),
                ..xbox()
            },
        );
        visit.told(Told::Account {
            username: read.map(str::to_owned),
        });
        value(&visit, "Account", "Profile").to_owned()
    };
    assert_eq!(name(Some("Kim"), Some("saved"), Some("read")), "Kim");
    assert_eq!(name(Some(" "), Some("saved"), Some("read")), "read");
    assert_eq!(name(None, Some("saved"), None), "saved");
    assert_eq!(name(None, Some(""), None), "Silo");
}

#[test]
fn playback_on_a_server_without_the_newer_settings() {
    let mut library = Library::new();
    library.lacks = vec!["buffering_quality_mode", "next_up_enabled"];
    let visit = open(library);
    assert_eq!(
        visit.screen.lines("Playback"),
        [
            "> Not measured yet",
            "# VIDEO",
            "Hardware decoding: On ›",
            "SDR brightness: Default (100 nits) ›",
            "# EPISODES",
            "Next episode: Profile setting · Auto-play ›",
            "Next up prompt: 30 seconds before end ›",
            "Skip intros: Profile setting · Ask to skip ›",
            "Skip credits: Profile setting · Off ›",
        ]
    );
    let next_episode = &visit.screen.row("Playback", "Next episode").description;
    assert!(next_episode.ends_with("Ask waits for you."));
}

#[test]
fn playback_with_values_of_this_xbox() {
    let library = Library::new()
        .with(DEVICE, "next_up_enabled", false)
        .with(DEVICE, "next_up_prompt_seconds", 90)
        .with(DEVICE, "intro_skip_mode", "always")
        .with(DEVICE, "auto_skip_credits", true)
        .with(DEVICE, "buffering_quality_mode", "ask");
    let visit = open_with(
        library,
        OnThisXbox {
            hardware_decoding: DecodingMode::Above1080p,
            sdr_white_nits: 150,
            ..xbox()
        },
    );
    assert_eq!(
        visit.screen.lines("Playback"),
        [
            "# QUALITY",
            "Buffering quality: Ask first ›",
            "> Not measured yet",
            "# VIDEO",
            "Hardware decoding: 4K Only ›",
            "SDR brightness: 150 nits ›",
            "# EPISODES",
            "Next episode: Off ›",
            "Next up prompt: 1 minute before end › (locked)",
            "Skip intros: Skip automatically ›",
            "Skip credits: On ›",
        ]
    );
    let row = |label| &visit.screen.row("Playback", label).description;
    assert!(row("Next episode").ends_with("Off closes the player."));
    assert!(row("Next up prompt").starts_with("Locked while Next episode is Off"));
}

#[test]
fn the_audio_language_is_the_profiles_or_this_xboxs() {
    let line = |library| open(library).screen.lines("Audio");
    let language = |scope, tag: &str| Library::new().with(scope, "audio_language", tag);
    let profiles = ["Audio language: Profile setting ›"];
    assert_eq!(line(Library::new()), profiles);
    assert_eq!(line(language(PROFILE, "de")), profiles);
    assert_eq!(line(language(DEVICE, "de")), ["Audio language: German ›"]);
    let original = ["Audio language: Original language ›"];
    assert_eq!(line(language(DEVICE, "x-silo-original")), original);

    let mut old = Library::new();
    old.revision = 34;
    let has_original = |library| {
        let visit = open(library);
        let row = visit.screen.row("Audio", "Audio language");
        row.description.contains("Original language")
    };
    assert!(has_original(Library::new()));
    assert!(!has_original(old));
}

const LOOK: [&str; 14] = [
    "Use Xbox caption settings: Off",
    "Keep look on this Xbox only: Off",
    "Font size: Large ›",
    "Font: Sans-serif ›",
    "Colour: White ›",
    "Opacity: 100% ›",
    "Outline: Off",
    "Outline colour: Black ›",
    "Background style: Box ›",
    "Background opacity: 75% ›",
    "Background colour: Black ›",
    "Position: Bottom ›",
    "Reset look:  !",
    "",
];

#[test]
fn subtitles() {
    let visit = open(Library::new());
    let start = [
        "When to show subtitles: Auto ›",
        "Subtitle language: None ›",
        "Forced subtitles: On",
        "# LOOK",
        "~ Subtitles will look like this",
    ];
    assert_eq!(
        visit.screen.lines("Subtitles"),
        [&start, &LOOK[..13]].concat()
    );
}

#[test]
fn an_older_server_has_no_text_opacity() {
    let mut library = Library::new();
    library.revision = 13;
    let visit = open(library);
    let labels: Vec<&str> = visit
        .screen
        .rows("Subtitles")
        .iter()
        .map(|row| row.label.as_str())
        .collect();
    assert!(!labels.contains(&"Opacity"));
    assert_eq!(labels.len(), 15);
}

#[test]
fn a_look_from_another_app_shows_its_own_values() {
    let library = Library::new()
        .with(
            DEVICE,
            "subtitle_appearance",
            json!({ "fontFamily": "Futura", "fontColor": "#123456", "textOutline": true, "textOpacity": 42,
                "backgroundStyle": "shadow", "position": "lower-third", "fontSize": "xxlarge" }),
        )
        .with(PROFILE, "subtitle_language", "pt-BR")
        .with(PROFILE, "subtitle_mode", "always")
        .with(PROFILE, "show_forced_subtitles", false);
    let visit = open(library);
    let lines = visit.screen.lines("Subtitles");
    assert_eq!(
        lines[..3],
        [
            "When to show subtitles: Always ›",
            "Subtitle language: Portuguese (Brazil) ›",
            "Forced subtitles: Off",
        ]
    );
    assert_eq!(
        lines[6..17],
        [
            "Keep look on this Xbox only: On",
            "Font size: XX-Large ›",
            "Font: Futura ›",
            "Colour: #123456 ›",
            "Opacity: 42% ›",
            "Outline: On",
            "Outline colour: Black ›",
            "Background style: Drop Shadow ›",
            "Background opacity: 75% ›",
            "Background colour: Black ›",
            "Position: Lower Third ›",
        ]
    );
}

#[test]
fn xbox_captions_lock_the_look() {
    let visit = open_with(
        Library::new(),
        OnThisXbox {
            uses_xbox_captions: true,
            ..xbox()
        },
    );
    for row in visit.screen.rows("Subtitles") {
        let is_of_the_look = LOOK[1..12]
            .iter()
            .any(|line| line.starts_with(&format!("{}:", row.label)));
        assert_eq!(row.locked, is_of_the_look, "{}", row.label);
        let why = "Turn off Use Xbox caption settings to adjust Bale’s subtitle look.";
        assert_eq!(row.description == why, is_of_the_look, "{}", row.label);
    }
}

#[test]
fn appearance_and_about() {
    let visit = open(Library::new());
    assert_eq!(
        visit.screen.lines("Appearance"),
        [
            "Accent colour: Server ›",
            "Home sections:  ›",
            "# TOP MENU",
            "Show audiobooks: On",
        ]
    );
    assert_eq!(
        visit.screen.lines("About"),
        ["App version: 1.2.3", "Privacy policy:  ›", "Licences:  ›"]
    );
}

#[test]
fn every_row_says_what_it_does() {
    let visit = open(Library::new());
    for category in CategoryId::ALL {
        for row in visit.screen.rows(category.label()) {
            assert!(row.description.ends_with('.'), "{}", row.label);
        }
    }
}

#[test]
fn signing_out_says_what_goes() {
    let visit = open(Library::new());
    let rows = visit.screen.rows("Account");
    let sign_out = rows.iter().find(|row| row.label == "Sign out").unwrap();
    let hint = "Sign out of this account. It and its settings leave this Xbox; signing out of a server's only account removes the server too.";
    assert_eq!(sign_out.description, hint);
}
