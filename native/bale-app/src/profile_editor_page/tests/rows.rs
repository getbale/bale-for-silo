//! What the rows say and do.

use super::*;

#[test]
fn each_row_says_what_it_does_while_it_has_focus() {
    let mut visit = shown(Some("sam"));
    for (row, text) in [
        ("PIN", "Asks for a 4-digit PIN before this profile opens."),
        (
            "Kids profile",
            "Limits this profile to kid-friendly ratings and the libraries you choose.",
        ),
        ("Maximum rating", "Can watch titles of any rating."),
        (
            "Libraries",
            "Choose which libraries this profile can watch.",
        ),
    ] {
        visit.go_to(row);
        assert_eq!(visit.description(), Some((text, false)));
    }
    for control in ["Save", "Delete profile", "Change picture", "Name"] {
        visit.go_to(control);
        assert_eq!(visit.description(), None);
    }
    let said: Vec<_> = visit.said.iter().map(|(_, name)| name.as_str()).collect();
    assert_eq!(
        said,
        [
            "PIN, Off",
            "Kids profile, Off",
            "Maximum rating, Any",
            "Libraries, All",
            "Save",
            "Delete profile",
            "Change picture"
        ]
    );
}

#[test]
fn a_kids_profile_gets_limits() {
    let mut visit = shown(None);
    visit.press("Kids profile");
    let values = ["Kids profile", "Maximum rating", "Libraries"];
    let values = values.map(|row| visit.screen.value(row).to_owned());
    assert_eq!(values, ["On", "PG", "0 of 2"]);
    // The value that changed is said again.
    assert_eq!(
        visit.said.last(),
        Some(&(None, "Kids profile, On".to_owned()))
    );
    visit.go_to("Maximum rating");
    assert_eq!(
        visit.description(),
        Some(("Can watch titles rated PG and below.", false))
    );
    visit.press("Kids profile");
    assert_eq!(visit.screen.value("Maximum rating"), "Any");
    assert_eq!(visit.screen.value("Libraries"), "All");
}

#[test]
fn a_rating_is_chosen_once() {
    let mut visit = shown(None);
    visit.press("Maximum rating");
    let choice = visit.screen.choice.as_ref().unwrap();
    assert_eq!(choice.title, "Maximum rating");
    assert_eq!(choice.hint, "Back closes without a change");
    assert_eq!(
        visit.screen.options(),
        (vec!["G", "PG", "PG-13", "R", "NC-17", "Any"], vec!["Any"])
    );
    assert_eq!(visit.said.last(), Some(&(None, "Any, Selected".to_owned())));
    visit.pick("R");
    assert!(visit.screen.choice.is_none());
    assert_eq!(visit.screen.value("Maximum rating"), "R");
    assert_eq!(
        visit.said.last(),
        Some(&(None, "Maximum rating, R".to_owned()))
    );
    // Back changes nothing.
    visit.press("Maximum rating");
    assert!(visit.go(Key::Up));
    assert!(!visit.go(Key::Back) && visit.go_on(Key::Back));
    assert!(visit.screen.choice.is_none());
    assert_eq!(visit.screen.value("Maximum rating"), "R");
    assert!(visit.asked.is_empty(), "{:?}", visit.asked);
}

#[test]
fn a_rating_that_the_choices_dont_have_comes_first() {
    let mut visit = editor(Some("sam"));
    visit.library().profiles[1]["max_content_rating"] = json!("TV-MA");
    visit.enter();
    visit.press("Maximum rating");
    let (options, checked) = visit.screen.options();
    assert_eq!((options[0], options.len()), ("TV-MA", 7));
    assert_eq!(checked, ["TV-MA"]);
}

#[test]
fn libraries_are_checked_one_by_one() {
    let mut visit = shown(None);
    visit.press("Libraries");
    let choice = visit.screen.choice.as_ref().unwrap();
    assert_eq!(choice.title, "Libraries");
    assert_eq!(choice.hint, "Press Back when you're done");
    // A TV has nothing to read books with.
    assert_eq!(
        visit.screen.options(),
        (
            vec!["All libraries", "Movies", "Shows"],
            vec!["All libraries"]
        )
    );
    visit.pick("Shows");
    assert_eq!(visit.screen.options().1, ["Shows"]);
    assert_eq!(
        visit.said.last(),
        Some(&(None, "Shows, Selected".to_owned()))
    );
    assert_eq!(visit.screen.value("Libraries"), "1 of 2");
    visit.pick("Movies");
    assert_eq!(visit.screen.options().1, ["Movies", "Shows"]);
    visit.pick("Shows");
    assert_eq!(visit.screen.options().1, ["Movies"]);
    assert!(visit.go_on(Key::Back));
    // Focus starts on the first one that is checked.
    visit.press("Libraries");
    assert_eq!(visit.screen.choice.as_ref().unwrap().selected, Some(1));
    visit.pick("All libraries");
    assert_eq!(visit.screen.options().1, ["All libraries"]);
    assert!(visit.go_on(Key::Back));
    assert_eq!(visit.screen.value("Libraries"), "All");
}

#[test]
fn libraries_that_cant_be_read_are_tried_again() {
    let mut visit = editor(None);
    visit.is_slow = true;
    visit.enter();
    // While they are on their way there is nothing to open.
    visit.press("Libraries");
    assert_eq!(visit.waiting.len(), 2);
    assert!(visit.screen.choice.is_none());
    visit.fail(ApiError::Unreadable);
    assert_eq!(visit.screen.value("Libraries"), "Try again");
    // Its own error is no error of the page.
    let error = Some(("Failed to load libraries", false));
    assert_eq!(visit.description(), error);
    visit.answer();
    visit.press("Libraries");
    assert_eq!(visit.screen.value("Libraries"), "Loading…");
    assert_eq!(visit.description(), error);
    visit.answer();
    assert_eq!(visit.screen.value("Libraries"), "All");
    assert_eq!(
        visit.description(),
        Some(("Choose which libraries this profile can watch.", false))
    );
}

#[test]
fn an_account_can_have_no_libraries() {
    let mut visit = editor(None);
    visit.library().libraries.clear();
    visit.enter();
    visit.go_to("Libraries");
    assert_eq!(
        visit.description(),
        Some(("No libraries are available to assign.", false))
    );
    visit.press("Libraries");
    assert_eq!(visit.screen.options().0, ["All libraries"]);
}

// ---- The PIN

fn pad(name: &str, id: &str, picture: &str) -> Request {
    Request::AskPin {
        title: "Choose a PIN",
        profile: viewer(id, name, Some(picture)),
    }
}

#[test]
fn a_pin_is_chosen_on_the_pad() {
    let mut visit = shown(Some("sam"));
    visit.press("PIN");
    assert_eq!(visit.asked, [pad("Sam", "sam", SAMS_PICTURE)]);
    // The page has nothing to say while the pad has the keys.
    visit.told(Told::RestoreFocus);
    assert!(visit.go_on(Key::Back));
    assert_eq!(visit.asked.len(), 1);
    visit.told(digits("1234"));
    assert_eq!(visit.asked[1..], [Request::ClosePin, Request::FocusPage]);
    assert_eq!(visit.screen.value("PIN"), "On");
    assert_eq!(visit.screen.focused(), "PIN, On");
}

#[test]
fn the_pad_can_be_left_without_a_pin() {
    let mut visit = shown(None);
    visit.press("PIN");
    visit.told(Told::PinLeft);
    assert_eq!(visit.asked.last(), Some(&Request::FocusPage));
    assert_eq!(visit.screen.value("PIN"), "Off");
}

#[test]
fn a_pin_that_is_there_is_changed_or_removed() {
    let mut visit = shown(Some("parent"));
    visit.press("PIN");
    let options = vec!["Change PIN", "Remove PIN"];
    assert_eq!(visit.screen.options(), (options, vec![]));
    assert_eq!(visit.screen.choice.as_ref().unwrap().title, "PIN");
    visit.pick("Change PIN");
    let picture = "https://silo.example/parent.png";
    assert_eq!(visit.asked, [pad("Parent", "parent", picture)]);
    visit.told(Told::PinLeft);
    assert_eq!(visit.screen.value("PIN"), "On");
    visit.press("PIN");
    visit.pick("Remove PIN");
    assert_eq!(visit.screen.value("PIN"), "Off");
}
