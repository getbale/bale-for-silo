mod household;
mod pin;

use std::sync::Arc;

use bale_core::http_request::Failure;
use bale_core::test_http::Reply;
use serde_json::{Value, json};
use ui::input::Action as Key;

use super::*;
use crate::host::Viewer;
use crate::test_visit::profiles::ProfilesScreen;
use crate::test_visit::{Library, Visit, attach};

/// The account on the server, and what it answers to a PIN.
struct Account {
    profiles: Vec<Value>,
    limit: Option<i64>,
    proof: Value,
    status: u16,
}

impl Library for Account {
    fn answer(&self, target: &str, _: &[u8]) -> Reply {
        let body = match target {
            "/api/v2/profiles" => json!({ "items": self.profiles, "max_profiles": self.limit }),
            _ => self.proof.clone(),
        };
        Reply::Full {
            status: self.status,
            headers: vec![("content-type".into(), "application/json".into())],
            body: body.to_string().into_bytes(),
        }
    }
}

type Picker = Visit<ProfilesPage, ProfilesScreen, Account>;

fn parent() -> Value {
    json!({ "id": "parent", "name": "Parent", "is_primary": true, "has_pin": true,
        "avatar_url": "https://silo.example/parent.png" })
}

fn viewer_profile() -> Value {
    json!({ "id": "viewer", "name": "viewer" })
}

fn child() -> Value {
    json!({ "id": "child", "name": "Kids", "is_child": true })
}

fn visit_of(start: Start, profiles: Vec<Value>) -> Picker {
    let household = Arc::new(Household::default());
    if start.is_sample {
        household.become_sample();
    }
    let page = ProfilesPage::new(start, Arc::clone(&household));
    let mut visit = Visit::of(
        page,
        Account {
            profiles,
            limit: None,
            proof: json!({ "valid": true, "profile_token": "proof" }),
            status: 200,
        },
    );
    visit.memory.household = household;
    visit
}

/// Before it is on screen: a primary profile with a PIN, a plain one, and a child's.
fn family() -> Picker {
    visit_of(Start::default(), vec![parent(), viewer_profile(), child()])
}

/// On screen for a viewer who has said already whether Bale opens a profile when it starts.
fn attached(profile: Option<&str>) -> Attach {
    let mut attach = attach();
    attach.last_viewer = Some(LastViewer {
        profile: profile.map(str::to_owned),
        account: Some("fox".to_owned()),
        reads_account: false,
        is_offer_open: false,
    });
    attach
}

fn shown() -> Picker {
    let mut visit = family();
    visit.enter_as(attached(None));
    visit.asked.clear();
    visit.said.clear();
    visit
}

impl Picker {
    fn covers(&self) -> Vec<(Cover, Option<&str>)> {
        let asked = self.asked.iter().filter_map(|request| match request {
            Request::Cover { cover, text } => Some((*cover, text.as_deref())),
            _ => None,
        });
        asked.collect()
    }

    fn has_asked(&self, request: &Request) -> bool {
        self.asked.contains(request)
    }
}

fn pad(id: &str, name: &str, title: &'static str, picture: Option<&str>) -> Request {
    Request::AskPin {
        title,
        profile: Viewer {
            id: id.to_owned(),
            name: name.to_owned(),
            picture: picture.map(str::to_owned),
        },
    }
}

fn digits(digits: &str) -> Told {
    Told::Pin {
        digits: Text(digits.to_owned()),
    }
}

fn opens(id: &str, name: &str, proof: Option<&str>) -> Request {
    Request::OpenProfile {
        profile: Viewer {
            id: id.to_owned(),
            name: name.to_owned(),
            picture: None,
        },
        proof: proof.map(|proof| Text(proof.to_owned())),
    }
}

// ---- Loading

#[test]
fn the_start_screen_stands_in_until_the_profiles_are_there() {
    let mut visit = family();
    visit.is_slow = true;
    visit.enter_as(attached(None));
    assert_eq!(visit.covers(), [(Cover::Start, None)]);
    assert!(visit.screen.content.is_none());
    // Nothing behind it takes a key, and the bar has no button.
    assert!(visit.has_asked(&Request::BackButton { shown: false }));
    for key in [Key::Up, Key::Down, Key::Left, Key::Right, Key::Select] {
        assert!(visit.press_beside(key));
    }
    visit.answer();
    assert_eq!(visit.covers()[1..], [(Cover::None, None)]);
    assert!(visit.has_asked(&Request::ProfileCount { count: 3 }));
    let content = visit.screen.content();
    assert_eq!(content.title, "Who's watching?");
    assert_eq!(content.subtitle, "Signed in as fox");
    assert!(!content.subtitle_secondary && content.error.is_empty());
    let tiles = ["Parent", "viewer", "Kids", "Add profile"];
    assert_eq!(visit.screen.tiles(), tiles);
    let buttons = ["Manage profiles", "Change account", "Sign out"];
    assert_eq!(visit.screen.buttons(), buttons);
    assert_eq!(visit.screen.focused(), "Parent");
    assert_eq!(visit.asked.last(), Some(&Request::FocusPage));
}

#[test]
fn a_tile_says_what_is_special_about_its_profile() {
    let visit = shown();
    let tiles = &visit.screen.content().tiles;
    let spoken: Vec<_> = tiles.iter().map(|tile| tile.spoken.as_str()).collect();
    let expected = [
        "Parent, PIN protected",
        "viewer",
        "Kids, Kids profile",
        "Add profile",
    ];
    assert_eq!(spoken, expected);
    let initials: Vec<_> = tiles.iter().map(|tile| tile.initial.as_str()).collect();
    assert_eq!(initials[..3], ["P", "V", "K"]);
    assert!(tiles[0].locked && !tiles[1].locked && !tiles[0].badge);
    assert_eq!(
        tiles[0].tint,
        Some(bale_core::avatar_presets::tile_tint("parent"))
    );
    let picture = tiles[0].picture.as_deref();
    assert_eq!(picture, Some("https://silo.example/parent.png"));
    assert!(tiles[3].add && tiles[3].tint.is_none());
}

#[test]
fn the_drawn_page_gets_the_profiles_pictures() {
    let mut visit = shown();
    let key = "https://silo.example/parent.png".to_owned();
    let event = profiles_content::Event::Want(vec![key.clone(), "gone".to_owned()]);
    let steps = visit.page.step(page::Event::Drawn { event, place: 0 });
    let [Step::Pictures(pictures)] = &steps[..] else {
        panic!("no pictures");
    };
    assert_eq!(pictures[0].0, key);
    assert!(pictures[0].1.is_some() && pictures[1].1.is_none());
}

#[test]
fn a_failure_takes_the_whole_page_until_retry() {
    let mut visit = family();
    visit.is_slow = true;
    visit.enter_as(attached(None));
    visit.fail(ApiError::NoAnswer(Failure::Timeout));
    let network = Some("Network error. Please try again.");
    assert_eq!(visit.covers()[1..], [(Cover::Error, network)]);
    assert!(visit.screen.content.is_none());
    // Every direction stays on Retry.
    assert!(visit.press_beside(Key::Up) && visit.press_beside(Key::Down));
    visit.told(Told::WarningRetry);
    assert_eq!(visit.covers()[2..], [(Cover::Start, None)]);
    visit.fail(ApiError::Unreadable);
    let own = Some("Failed to load profiles");
    assert_eq!(visit.covers()[3..], [(Cover::Error, own)]);
    visit.told(Told::WarningRetry);
    visit.answer();
    assert_eq!(visit.covers()[5..], [(Cover::None, None)]);
    assert_eq!(visit.screen.focused(), "Parent");
}

#[test]
fn a_failure_beside_profiles_is_a_line() {
    let mut visit = shown();
    visit.press("Change account");
    visit.asked.clear();
    visit.leave();
    visit.is_slow = true;
    visit.enter_as(attached(None));
    assert_eq!(visit.covers(), [(Cover::None, None)]);
    visit.fail(ApiError::NoAnswer(Failure::Timeout));
    assert_eq!(visit.covers().len(), 1);
    let content = visit.screen.content();
    assert_eq!(content.error, "Network error. Please try again.");
    assert_eq!(content.tiles.len(), 4);
    assert_eq!(visit.screen.focused(), "Change account");
}

#[test]
fn profiles_that_could_not_be_read_are_once_more_when_the_server_is_back() {
    let mut visit = family();
    visit.is_slow = true;
    visit.enter_as(attached(Some("child")));
    visit.fail(ApiError::Unreadable);
    visit.told(Told::ServerBack);
    assert!(visit.waiting.is_empty());
    visit.told(Told::WarningRetry);
    visit.fail(ApiError::NoAnswer(Failure::Timeout));
    visit.told(Told::ServerBack);
    visit.answer();
    assert_eq!(visit.screen.focused(), "Kids");

    // Beside profiles focus stays where it is.
    let mut visit = shown();
    visit.press("Change account");
    visit.leave();
    visit.is_slow = true;
    visit.enter_as(attached(None));
    visit.fail(ApiError::NoAnswer(Failure::Timeout));
    visit.told(Told::ServerBack);
    visit.answer();
    assert!(visit.screen.content().error.is_empty());
    assert_eq!(visit.screen.focused(), "Change account");
}

#[test]
fn an_account_without_profiles_has_only_its_buttons() {
    let mut visit = visit_of(Start::default(), Vec::new());
    visit.enter_as(attached(None));
    assert!(visit.screen.tiles().is_empty());
    assert!(visit.screen.content().error.is_empty());
    assert_eq!(visit.screen.buttons(), ["Change account", "Sign out"]);
    assert_eq!(visit.screen.focused(), "Change account");
}

#[test]
fn a_household_without_a_primary_profile_is_not_managed() {
    let mut visit = visit_of(Start::default(), vec![viewer_profile(), child()]);
    visit.enter_as(attached(None));
    assert_eq!(visit.screen.tiles(), ["viewer", "Kids"]);
    assert_eq!(visit.screen.buttons(), ["Change account", "Sign out"]);
}

#[test]
fn add_goes_when_there_is_no_room() {
    let mut visit = family();
    visit.library().limit = Some(3);
    visit.enter_as(attached(None));
    assert_eq!(visit.screen.tiles(), ["Parent", "viewer", "Kids"]);
    visit.library().limit = Some(4);
    visit.leave();
    visit.enter_as(attached(None));
    assert_eq!(visit.screen.tiles().len(), 4);
}

#[test]
fn the_accounts_name_is_read_when_the_server_has_not_said_it() {
    let mut visit = family();
    let mut attach = attached(None);
    attach.last_viewer = Some(LastViewer {
        reads_account: true,
        ..LastViewer::default()
    });
    visit.enter_as(attach);
    assert_eq!(visit.screen.content().subtitle, "");
    assert!(visit.has_asked(&Request::ReadAccount));
    let username = Some("fox".to_owned());
    visit.told(Told::Account { username });
    assert_eq!(visit.screen.content().subtitle, "Signed in as fox");
    assert_eq!(visit.screen.focused(), "Parent");
    assert!(!shown().has_asked(&Request::ReadAccount));
}

#[test]
fn a_page_of_another_account_shows_and_asks_nothing() {
    let mut visit = family();
    let mut attach = attached(None);
    attach.current = false;
    visit.enter_as(attach);
    assert!(visit.requests().is_empty() && visit.screen.content.is_none());
    visit.told(Told::WarningRetry);
    visit.told(digits("1234"));
    assert!(visit.requests().is_empty());
}

// ---- Focus

#[test]
fn focus_starts_on_the_profile_that_was_open() {
    let mut visit = family();
    visit.enter_as(attached(Some("child")));
    assert_eq!(visit.screen.focused(), "Kids");
    // One that is gone gives it to the first.
    let mut visit = family();
    visit.enter_as(attached(Some("gone")));
    assert_eq!(visit.screen.focused(), "Parent");
}

#[test]
fn another_choice_starts_with_the_profiles_that_are_known() {
    let mut first = shown();
    first.leave();
    let household = Arc::clone(&first.memory.household);
    let mut visit = family();
    visit.page = ProfilesPage::new(Start::default(), Arc::clone(&household));
    visit.memory.household = household;
    visit.is_slow = true;
    visit.enter_as(attached(Some("viewer")));
    assert_eq!(visit.covers(), [(Cover::None, None)]);
    assert_eq!(visit.screen.tiles().len(), 4);
    assert_eq!(visit.screen.focused(), "viewer");
    // They are read again all the same.
    visit.library().profiles.pop();
    visit.answer();
    assert_eq!(visit.screen.tiles(), ["Parent", "viewer", "Add profile"]);
}

#[test]
fn a_screen_reader_hears_what_has_focus() {
    let mut visit = shown();
    assert!(visit.go(Key::Right));
    assert!(visit.go(Key::Down));
    let said: Vec<_> = visit.said.iter().map(|said| said.1.as_str()).collect();
    assert_eq!(said, ["viewer", "Manage profiles"]);
}

#[test]
fn a_return_goes_to_the_button_that_led_away() {
    let mut visit = shown();
    assert!(visit.go(Key::Right) && visit.go(Key::Right));
    assert!(visit.go(Key::Down) && visit.go(Key::Right));
    visit.press("Change account");
    assert_eq!(visit.asked, [Request::ChangeAccount]);
    visit.leave();
    visit.enter_as(attached(None));
    assert_eq!(visit.screen.focused(), "Change account");
    // Up goes to the profile that had focus before it.
    assert!(visit.go(Key::Up));
    assert_eq!(visit.screen.focused(), "Kids");
}

#[test]
fn focus_comes_back_after_something_over_the_page() {
    let mut visit = shown();
    visit.press("Sign out");
    assert_eq!(visit.asked.last(), Some(&Request::SignOut));
    visit.asked.clear();
    visit.told(Told::RestoreFocus);
    assert_eq!(visit.asked, [Request::FocusPage]);
    assert_eq!(visit.screen.focused(), "Sign out");
}

#[test]
fn up_from_the_first_row_leaves_for_the_bar() {
    let mut visit = shown();
    assert!(!visit.go(Key::Up));
    assert!(!visit.go_on(Key::Up));
}

// ---- Choosing a profile

#[test]
fn a_profile_without_a_pin_opens_at_once() {
    let mut visit = shown();
    visit.press("viewer");
    assert_eq!(visit.asked, [opens("viewer", "viewer", None)]);
    // Nothing more happens while the page goes.
    visit.press("Kids");
    assert!(visit.go_on(Key::Back));
    assert_eq!(visit.asked.len(), 1);
}

#[test]
fn a_profile_without_an_id_does_nothing() {
    let mut visit = visit_of(Start::default(), vec![json!({ "name": "Nobody" })]);
    visit.enter_as(attached(None));
    visit.asked.clear();
    visit.press("Nobody");
    assert!(visit.asked.is_empty());
}

#[test]
fn the_first_choice_asks_whether_to_remember_it() {
    for (answer, value) in [(Told::Confirmed, "true"), (Told::Dismissed, "false")] {
        let mut visit = family();
        let mut attach = attached(None);
        attach.last_viewer.as_mut().unwrap().is_offer_open = true;
        visit.enter_as(attach);
        visit.asked.clear();
        visit.press("Kids");
        let offer = Request::Offer {
            title: "Open Kids automatically?".to_owned(),
            text: "Bale can skip Who's watching and open this profile when it starts on this TV. You can change this later in Settings.",
            accept: "Remember",
            decline: "Ask every time",
        };
        assert_eq!(visit.asked, [offer]);
        // Focus stays with the question.
        visit.told(Told::RestoreFocus);
        assert_eq!(visit.asked.len(), 1);
        visit.answer_question(answer);
        let saved = Request::SaveSetting {
            setting: Setting::OpensLastProfile,
            value: Some(value.to_owned()),
        };
        assert_eq!(visit.asked[1..], [saved, opens("child", "Kids", None)]);
    }
}

// ---- Leaving

#[test]
fn back_leaves_the_choice_and_can_be_pressed_again() {
    let mut visit = shown();
    assert!(visit.go_on(Key::Back));
    assert!(visit.go_on(Key::Back));
    assert_eq!(visit.asked, [Request::LeaveProfiles]);
    // Nothing opens while the host looks whether the last profile can come back.
    visit.press("viewer");
    assert_eq!(visit.asked.len(), 1);
    visit.told(Told::Stays);
    assert!(visit.go_on(Key::Back));
    assert_eq!(visit.asked.len(), 2);
}

#[test]
fn back_leaves_while_the_profiles_load_or_failed() {
    let mut visit = family();
    visit.is_slow = true;
    visit.enter_as(attached(None));
    assert!(visit.press_beside(Key::Back));
    assert_eq!(visit.asked.last(), Some(&Request::LeaveProfiles));
    visit.told(Told::Stays);
    visit.fail(ApiError::Unreadable);
    assert!(visit.press_beside(Key::Back));
    assert_eq!(visit.asked.last(), Some(&Request::LeaveProfiles));
}

#[test]
fn nothing_happens_any_more_while_the_viewer_signs_out() {
    let mut visit = shown();
    visit.leave();
    visit.is_slow = true;
    visit.enter_as(attached(None));
    visit.press("Sign out");
    visit.told(Told::SigningOut);
    visit.asked.clear();
    visit.answer();
    visit.press("viewer");
    assert!(visit.go_on(Key::Back));
    assert!(visit.asked.is_empty());
}
