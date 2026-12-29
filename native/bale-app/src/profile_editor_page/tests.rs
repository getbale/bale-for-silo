mod rows;
mod save;

use std::cell::RefCell;
use std::collections::VecDeque;

use bale_core::http_request::Failure;
use bale_core::test_http::Reply;
use serde_json::{Value, json};
use ui::input::Action as Key;

use super::*;
use crate::host::Viewer;
use crate::test_visit::signin::SignInScreen;
use crate::test_visit::{Library, Visit, attach};

/// The account on the server.
struct Account {
    profiles: Vec<Value>,
    libraries: Vec<Value>,
    /// What it answers to the next PIN and writes; after that, it does what is asked.
    answers: RefCell<VecDeque<(u16, Value)>>,
}

impl Library for Account {
    fn answer(&self, target: &str, body: &[u8]) -> Reply {
        let is_list = target == "/api/v2/profiles" && body.is_empty();
        let (status, body) = match target {
            _ if is_list => (200, json!({ "items": self.profiles })),
            "/api/v2/user/libraries" => (200, json!({ "items": self.libraries })),
            _ => self.answers.borrow_mut().pop_front().unwrap_or_else(|| {
                let sent: Value = serde_json::from_slice(body).unwrap_or_default();
                (200, json!({ "id": "sam", "name": sent["name"] }))
            }),
        };
        Reply::Full {
            status,
            headers: vec![("content-type".into(), "application/json".into())],
            body: body.to_string().into_bytes(),
        }
    }
}

type Editor = Visit<ProfileEditorPage, SignInScreen, Account>;

const SAMS_PICTURE: &str = "https://silo.example/sam.png";

fn parent() -> Value {
    json!({ "id": "parent", "name": "Parent", "is_primary": true, "has_pin": true,
        "avatar": "https://silo.example/parent.png", "avatar_url": "https://silo.example/parent.png" })
}

fn sam() -> Value {
    json!({ "id": "sam", "name": "Sam", "avatar": "https://silo.example/sam.png",
        "avatar_url": SAMS_PICTURE })
}

fn library(id: &str, name: &str, kind: &str) -> Value {
    json!({ "id": id, "name": name, "type": kind })
}

/// Before it is on screen. The picker has read the profiles, and the primary's PIN was given.
fn editor(profile: Option<&str>) -> Editor {
    let start = Start {
        profile: profile.map(str::to_owned),
        is_sample: false,
    };
    let household = Arc::new(Household::default());
    let account = Account {
        profiles: vec![parent(), sam()],
        libraries: vec![
            library("1", "Movies", "movies"),
            library("2", "Shows", "series"),
            library("3", "Books", "books"),
        ],
        answers: RefCell::default(),
    };
    let page = ProfileEditorPage::new(start, Arc::clone(&household));
    let mut visit = Visit::of(page, account);
    visit.memory.household = Arc::clone(&household);
    visit.read_as_the_picker();
    visit
}

/// On screen, with everything read.
fn shown(profile: Option<&str>) -> Editor {
    let mut visit = editor(profile);
    visit.enter();
    visit.asked.clear();
    visit.said.clear();
    visit
}

impl Editor {
    fn read_as_the_picker(&mut self) {
        let household = Arc::clone(&self.memory.household);
        let stop = bale_core::api::Stop::default();
        let api = Api {
            server: &self.server.base,
            headers: &[],
            stop: &stop,
        };
        let members = household.read(api).unwrap_or_default();
        if let Some(primary) = members.primary() {
            assert!(household.manage(primary, Some("proof".to_owned())));
        }
    }

    /// The description at the bottom, and whether it is an error.
    fn description(&self) -> Option<(&str, bool)> {
        let description = self.screen.content().description.as_ref()?;
        Some((&description.0, description.1))
    }

    fn error(&self) -> Option<&str> {
        self.description().filter(|(_, is_error)| *is_error)?;
        Some(self.description()?.0)
    }

    fn will_answer(&self, status: u16, body: Value) {
        self.library()
            .answers
            .borrow_mut()
            .push_back((status, body));
    }

    /// The last body that was sent.
    fn sent(&self) -> Value {
        serde_json::from_str(self.requests().last().unwrap()).unwrap()
    }

    fn title(&self) -> &str {
        match &self.screen.content().items[0].item {
            ui::signin_content::Item::Title(title) => title,
            other => panic!("{other:?}"),
        }
    }
}

fn digits(digits: &str) -> Told {
    Told::Pin {
        digits: Text(digits.to_owned()),
    }
}

fn viewer(id: &str, name: &str, picture: Option<&str>) -> Viewer {
    Viewer {
        id: id.to_owned(),
        name: name.to_owned(),
        picture: picture.map(str::to_owned),
    }
}

// ---- Opening

#[test]
fn a_new_profile_starts_empty_on_its_name() {
    let mut visit = editor(None);
    visit.is_slow = true;
    visit.enter();
    assert_eq!(visit.title(), "New profile");
    assert_eq!(
        visit.asked[0],
        Request::Page {
            title: "New profile".to_owned()
        }
    );
    // Nothing of it is waited for.
    assert!(!visit.screen.content().loading);
    assert_eq!(visit.typing.as_deref(), Some("name"));
    assert_eq!(visit.field_text("name"), "");
    assert_eq!(visit.screen.buttons(), [("Create profile", false)]);
    let side = visit.screen.content().side.clone().unwrap();
    assert_eq!((side.name.as_str(), side.placeholder), ("Name", true));
    assert_eq!(
        (side.initial.as_str(), side.button.as_str()),
        ("", "Change picture")
    );
    assert!(side.picture.is_some());
    let rows = ["PIN", "Kids profile", "Maximum rating", "Libraries"];
    let values = rows.map(|row| visit.screen.value(row).to_owned());
    assert_eq!(values, ["Off", "Off", "Any", "Loading…"]);
    assert_eq!(visit.description(), None);
    // The libraries come first, as they are shown.
    let calls: Vec<_> = visit.waiting.iter().map(page::Call::name).collect();
    assert_eq!(calls, ["profile libraries", "profiles"]);
    visit.answer();
    assert_eq!(visit.screen.value("Libraries"), "All");
}

#[test]
fn the_names_field_is_the_first_ones_look() {
    let visit = shown(None);
    let [(field, _)] = &visit.fields[..] else {
        panic!("one field");
    };
    assert_eq!(field.placeholder, "Name");
    assert_eq!(field.icon, Some(ui::icon::Icon::User));
    assert_eq!(field.kind, ui::text_entry::Kind::Pill);
    let spec = &field.spec;
    assert_eq!((spec.limit, spec.scope), (200, ui::text_entry::Scope::Text));
    assert_eq!(spec.caret, ui::text_entry::Caret::WithKeyboard);
    assert!(spec.enabled && spec.opens && !spec.password);
}

#[test]
fn a_profile_is_read_before_it_is_changed() {
    let mut visit = editor(Some("sam"));
    visit.library().profiles[1]["name"] = json!("Samuel");
    visit.is_slow = true;
    visit.enter();
    assert_eq!(visit.title(), "Edit profile");
    // The skeleton, and a field that takes no text.
    assert!(visit.screen.content().loading);
    assert!(!visit.fields[0].0.spec.enabled && !visit.fields[0].0.spec.opens);
    visit.press("Save");
    visit.press("PIN");
    assert_eq!(visit.waiting.len(), 2);
    assert!(visit.asked.iter().all(|asked| matches!(
        asked,
        Request::Page { .. } | Request::FocusPage | Request::FocusedField { .. }
    )));
    visit.answer();
    visit.answer();
    assert!(!visit.screen.content().loading);
    assert_eq!(visit.field_text("name"), "Samuel");
    assert_eq!(
        visit.screen.buttons(),
        [("Save", true), ("Delete profile", true)]
    );
    let side = visit.screen.content().side.clone().unwrap();
    assert_eq!((side.name.as_str(), side.initial.as_str()), ("Samuel", "S"));
    assert_eq!(side.picture.as_deref(), Some(SAMS_PICTURE));
}

#[test]
fn the_primary_profile_cant_be_deleted() {
    let visit = shown(Some("parent"));
    assert_eq!(visit.screen.buttons(), [("Save", true)]);
    assert_eq!(visit.screen.value("PIN"), "On");
}

#[test]
fn a_profile_that_is_gone_or_cant_be_read_is_an_error() {
    let mut visit = editor(Some("sam"));
    visit.library().profiles.pop();
    visit.enter();
    assert_eq!(visit.error(), Some("Profile not found"));
    assert!(!visit.screen.content().loading);

    let mut visit = editor(Some("sam"));
    visit.is_slow = true;
    visit.enter();
    visit.answer();
    visit.fail(ApiError::Unreadable);
    assert_eq!(visit.error(), Some("Failed to load profile"));
    assert_eq!(visit.field_text("name"), "Sam");

    let mut visit = editor(Some("sam"));
    visit.is_slow = true;
    visit.enter();
    visit.answer();
    visit.fail(ApiError::NoAnswer(Failure::Timeout));
    assert_eq!(visit.error(), Some(crate::failure_text::PROFILE_NETWORK));
}

#[test]
fn who_adds_a_profile_doesnt_hear_that_the_others_cant_be_read() {
    let mut visit = editor(None);
    visit.is_slow = true;
    visit.enter();
    visit.answer();
    visit.fail(ApiError::Unreadable);
    assert_eq!(visit.error(), None);
}

#[test]
fn a_page_of_a_viewer_who_has_left_shows_and_reads_nothing() {
    let mut visit = editor(Some("sam"));
    let before = visit.requests().len();
    let mut attach = attach();
    attach.current = false;
    visit.enter_as(attach);
    assert!(visit.screen.content.is_none());
    assert_eq!(visit.requests().len(), before);
    assert!(matches!(&visit.asked[..], [Request::Page { .. }]));
}

// ---- The name

#[test]
fn the_name_is_kept_without_its_spaces_and_the_picture_follows_a_pause() {
    let mut visit = shown(None);
    let picture = |visit: &Editor| visit.screen.content().side.clone().unwrap().picture;
    visit
        .page
        .form
        .select_style(bale_core::avatar_presets::INITIALS);
    let first = picture(&visit);
    visit.type_in(" ann");
    let side = visit.screen.content().side.clone().unwrap();
    assert_eq!((side.name.as_str(), side.initial.as_str()), ("ann", "A"));
    assert!(!side.placeholder);
    assert_eq!(visit.screen.buttons(), [("Create profile", true)]);
    assert_eq!(picture(&visit), first);
    // Another letter starts the pause again.
    let before = visit.waits.clone();
    visit.type_in(" anna");
    assert_eq!(visit.waits.len(), 1);
    assert_ne!(visit.waits, before);
    visit.time_up();
    assert!(picture(&visit).unwrap().contains("seed=anna"));
    assert_eq!(visit.field_text("name"), " anna");
    // Only the field says what is in it.
    assert!(visit.said.is_empty());
}

#[test]
fn a_press_on_the_name_opens_the_keyboard_and_back_closes_it() {
    let mut visit = shown(None);
    visit.press("Name");
    assert!(visit.is_keyboard_up);
    visit.step(Event::Field(Notice::Keyboard {
        shown: true,
        by_controller: true,
    }));
    visit.asked.clear();
    assert!(visit.go_on(Key::Back));
    assert!(!visit.is_keyboard_up && visit.asked.is_empty());
    visit.step(Event::Field(Notice::Keyboard {
        shown: false,
        by_controller: true,
    }));
    visit.press("Name");
    let id = NAME.to_owned();
    visit.step(Event::Field(Notice::Submit { id }));
    assert!(!visit.is_keyboard_up);
    assert!(visit.go_on(Key::Back));
    assert_eq!(visit.asked.last(), Some(&Request::GoBack));
}

#[test]
fn typing_goes_to_the_name_only_while_it_has_focus() {
    let mut visit = shown(None);
    assert_eq!(visit.typing.as_deref(), Some("name"));
    assert!(visit.go(Key::Down));
    assert_eq!(visit.typing, None);
    assert_eq!(visit.said.last(), Some(&(None, "PIN, Off".to_owned())));
    assert!(visit.go(Key::Up));
    assert_eq!(visit.typing.as_deref(), Some("name"));
    // A dialog, or what is above the page.
    visit.step(Event::HostFocus(false));
    assert_eq!(visit.typing, None);
    visit.step(Event::HostFocus(true));
    assert_eq!(visit.typing.as_deref(), Some("name"));
    // Up from the name leaves the page's top.
    assert!(!visit.go(Key::Up) && !visit.go_on(Key::Up));
}

#[test]
fn a_screen_readers_text_is_a_name() {
    let mut visit = shown(None);
    let text = "Ann".to_owned();
    visit.told(Told::FieldText { text });
    assert_eq!(visit.field_text("name"), "Ann");
    assert_eq!(visit.screen.buttons(), [("Create profile", true)]);
}

// ---- Leaving

#[test]
fn only_the_picker_and_the_pictures_take_the_managing_along() {
    let mut visit = shown(Some("sam"));
    assert!(visit.go_on(Key::Back));
    assert_eq!(visit.asked, [Request::GoBack]);
    visit.leave();
    assert!(visit.memory.household.is_managed());

    let mut visit = shown(Some("sam"));
    visit.leave();
    assert!(!visit.memory.household.is_managed());
}

#[test]
fn what_is_filled_in_is_there_after_the_choice_of_a_picture() {
    let mut visit = shown(Some("sam"));
    visit.type_in("Samuel");
    visit.press("Kids profile");
    visit.press("Change picture");
    assert_eq!(visit.asked.last(), Some(&Request::ChoosePicture));
    visit.leave();
    let household = Arc::clone(&visit.memory.household);
    let mut draft = household.draft().expect("the form is kept");
    draft.select_style(bale_core::avatar_presets::INITIALS);
    household.keep_draft(draft);
    visit.is_slow = true;
    visit.enter();
    assert!(!visit.screen.content().loading);
    assert_eq!(visit.screen.focused(), "Change picture");
    assert_eq!(visit.field_text("name"), "Samuel");
    assert_eq!(visit.screen.value("Kids profile"), "On");
    let picture = visit.screen.content().side.clone().unwrap().picture;
    assert!(picture.unwrap().contains("initials"));
    // What the server has now doesn't take its place.
    visit.answer();
    visit.answer();
    assert_eq!(visit.field_text("name"), "Samuel");
    assert!(household.draft().is_none());
}

#[test]
fn focus_comes_back_to_where_it_was() {
    let mut visit = shown(Some("sam"));
    visit.go_to("Maximum rating");
    visit.asked.clear();
    visit.told(Told::RestoreFocus);
    assert_eq!(visit.asked, [Request::FocusPage]);
    assert_eq!(visit.screen.focused(), "Maximum rating, Any");
}

#[test]
fn a_made_up_profile_reaches_no_server() {
    let start = Start {
        profile: Some("fixture-viewer".to_owned()),
        is_sample: true,
    };
    let mut visit = editor(None);
    let household = Arc::new(Household::default());
    household.become_sample();
    visit.memory.household = Arc::clone(&household);
    visit.page = ProfileEditorPage::new(start, household);
    let before = visit.requests().len();
    visit.enter();
    assert_eq!(visit.field_text("name"), "Sam");
    visit.press("Save");
    assert_eq!(visit.requests().len(), before);
    // Nor is the host's profile another one.
    let told = |asked: &Request| matches!(asked, Request::ProfileSaved { .. });
    assert!(!visit.asked.iter().any(told));
    assert_eq!(visit.asked.last(), Some(&Request::GoBack));
}
