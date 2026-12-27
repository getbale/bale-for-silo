//! Saving and deleting.

use super::*;

fn needs_pin() -> Value {
    json!({ "type": "https://silo.example/problems/profile_verification_required", "status": 403,
        "detail": "Verify the profile" })
}

fn saved(name: &str) -> Request {
    Request::ProfileSaved {
        profile: viewer("sam", name, None),
    }
}

fn primary_pad() -> Request {
    Request::AskPin {
        title: "Enter this PIN to manage profiles",
        profile: viewer("parent", "Parent", Some("https://silo.example/parent.png")),
    }
}

#[test]
fn a_new_profile_is_made_and_the_page_goes_back() {
    let mut visit = shown(None);
    visit.type_in("Ann");
    visit.is_slow = true;
    visit.press("Create profile");
    assert_eq!(visit.screen.buttons(), [("Saving…", true)]);
    // The name stays as it is, and nothing else takes a press.
    assert!(!visit.fields[0].0.spec.opens && visit.fields[0].0.spec.enabled);
    for control in [
        "Saving…",
        "PIN",
        "Kids profile",
        "Maximum rating",
        "Libraries",
    ] {
        visit.press(control);
    }
    visit.press("Change picture");
    visit.press("Name");
    assert_eq!(visit.waiting.len(), 1);
    assert!(visit.screen.choice.is_none() && !visit.is_keyboard_up);
    assert_eq!(visit.screen.value("Kids profile"), "Off");
    visit.answer();
    assert_eq!(visit.sent()["name"], "Ann");
    let last = visit.asked.len() - 2;
    assert_eq!(visit.asked[last..], [saved("Ann"), Request::GoBack]);
    visit.leave();
    assert!(visit.memory.household.is_managed());
}

#[test]
fn a_change_goes_to_the_profile() {
    let mut visit = shown(Some("sam"));
    visit.press("Kids profile");
    visit.press("Libraries");
    visit.pick("Movies");
    assert!(visit.go_on(Key::Back));
    visit.press("Save");
    let sent = visit.sent();
    assert_eq!(sent["is_child"], true);
    assert_eq!(sent["max_content_rating"], "PG");
    assert_eq!(sent["allowed_library_ids"], json!(["1"]));
    assert_eq!(visit.asked.last(), Some(&Request::GoBack));
    assert!(visit.asked.contains(&saved("Sam")));
}

#[test]
fn what_cant_be_saved_is_said_at_once() {
    let mut visit = shown(None);
    let before = visit.requests().len();
    visit.press("Create profile");
    assert_eq!(visit.error(), Some("Enter a profile name"));
    // It goes when something changes.
    visit.go_to("Kids profile");
    assert_eq!(visit.error(), Some("Enter a profile name"));
    visit.press("Kids profile");
    assert_eq!(visit.error(), None);
    visit.go_to("Name");
    visit.type_in(" SAM ");
    visit.press("Create profile");
    assert_eq!(
        visit.error(),
        Some("A profile with this name already exists")
    );
    visit.go_to("Name");
    visit.type_in("Ann");
    assert_eq!(visit.error(), None);
    visit.press("Create profile");
    assert_eq!(
        visit.error(),
        Some("Select at least one library for this profile.")
    );
    assert_eq!(visit.requests().len(), before);
}

#[test]
fn a_name_that_the_server_has_already_is_its_error() {
    let mut visit = shown(None);
    visit.type_in("Ann");
    visit.will_answer(409, json!({ "status": 409, "detail": "Name is taken" }));
    visit.press("Create profile");
    assert_eq!(visit.error(), Some("Name is taken"));
    assert_eq!(visit.screen.buttons(), [("Create profile", true)]);
    assert!(!visit.asked.contains(&Request::GoBack));
}

#[test]
fn a_failure_without_a_reason_says_what_failed() {
    for (profile, button, text) in [
        (None, "Create profile", "Failed to create profile"),
        (Some("sam"), "Save", "Failed to update profile"),
    ] {
        let mut visit = shown(profile);
        visit.type_in("Ann");
        visit.is_slow = true;
        visit.press(button);
        visit.fail(ApiError::Unreadable);
        assert_eq!(visit.error(), Some(text));
        assert_eq!(visit.screen.buttons()[0], (button, true));
    }
}

#[test]
fn back_leaves_a_save_behind() {
    let mut visit = shown(None);
    visit.type_in("Ann");
    visit.is_slow = true;
    visit.press("Create profile");
    assert!(visit.go_on(Key::Back));
    assert_eq!(visit.asked.last(), Some(&Request::GoBack));
    visit.leave();
    assert!(visit.waiting.is_empty());
}

// ---- The primary profile's PIN once more

#[test]
fn a_refused_write_is_made_again_after_the_primarys_pin() {
    let mut visit = shown(Some("sam"));
    visit.will_answer(403, needs_pin());
    visit.press("Save");
    let written = visit.sent();
    assert_eq!(visit.asked.last(), Some(&primary_pad()));
    assert_eq!(visit.screen.buttons()[0], ("Saving…", true));
    // A wrong one, and one that can't be checked.
    visit.will_answer(200, json!({ "valid": false }));
    visit.told(digits("1111"));
    let refused = |text: &str| Request::RefusePin {
        text: text.to_owned(),
    };
    let wrong = [Request::CheckingPin, refused("Wrong PIN. Try again.")];
    assert_eq!(visit.asked[visit.asked.len() - 2..], wrong);
    visit.is_slow = true;
    visit.told(digits("2222"));
    // One check at a time.
    visit.told(digits("3333"));
    assert_eq!(visit.waiting.len(), 1);
    visit.fail(ApiError::Unreadable);
    assert_eq!(visit.asked.last(), Some(&refused("Incorrect PIN")));
    visit.is_slow = false;
    visit.asked.clear();
    visit.will_answer(200, json!({ "valid": true, "profile_token": "new proof" }));
    visit.told(digits("1234"));
    let done = [
        Request::CheckingPin,
        Request::ClosePin,
        Request::FocusPage,
        saved("Sam"),
        Request::GoBack,
    ];
    assert_eq!(visit.asked, done);
    assert_eq!(visit.sent(), written);
    let request = visit.server.requests().pop().unwrap();
    let proof = request
        .headers
        .iter()
        .any(|(_, value)| value == "new proof");
    assert!(proof, "the new proof is sent");
}

#[test]
fn a_write_is_made_again_only_once() {
    let mut visit = shown(Some("sam"));
    visit.will_answer(403, needs_pin());
    visit.press("Save");
    visit.will_answer(200, json!({ "valid": true, "profile_token": "new proof" }));
    visit.will_answer(403, needs_pin());
    visit.told(digits("1234"));
    assert_eq!(visit.error(), Some("Verify the profile"));
    // The next one may ask again.
    visit.will_answer(403, needs_pin());
    visit.press("Save");
    assert_eq!(visit.asked.last(), Some(&primary_pad()));
}

#[test]
fn another_refusal_asks_for_no_pin() {
    let mut visit = shown(Some("sam"));
    visit.will_answer(403, json!({ "status": 403, "title": "Not allowed" }));
    visit.press("Save");
    assert_eq!(visit.error(), Some("Not allowed"));
}

#[test]
fn without_the_primarys_pin_nobody_manages_the_profiles() {
    let mut visit = shown(Some("sam"));
    visit.will_answer(403, needs_pin());
    visit.press("Save");
    visit.is_slow = true;
    visit.told(digits("1234"));
    visit.told(Told::PinLeft);
    // The check goes with the pad.
    assert!(visit.waiting.is_empty());
    assert_eq!(visit.error(), Some("Failed to update profile"));
    assert_eq!(visit.asked.last(), Some(&Request::FocusPage));
    assert!(!visit.memory.household.is_managed());
    assert_eq!(visit.screen.buttons()[0], ("Save", true));
}

// ---- Deleting

fn question() -> Request {
    Request::Question {
        title: "Delete Sam?".to_owned(),
        text: "This cannot be undone.".to_owned(),
        scrolls: false,
        confirm: "Delete profile",
        alternative: None,
        other: "Cancel",
        first: crate::host::Button::Other,
    }
}

#[test]
fn a_profile_is_deleted_after_a_question() {
    let mut visit = shown(Some("sam"));
    visit.press("Delete profile");
    assert_eq!(visit.asked, [question()]);
    visit.answer_question(Told::Dismissed);
    assert_eq!(visit.asked.last(), Some(&Request::FocusPage));
    assert_eq!(visit.screen.focused(), "Delete profile");

    visit.press("Delete profile");
    visit.is_slow = true;
    visit.answer_question(Told::Confirmed);
    assert_eq!(visit.waiting.len(), 1);
    // Back waits for it.
    let asked = visit.asked.len();
    assert!(visit.go_on(Key::Back));
    assert_eq!(visit.asked.len(), asked);
    visit.will_answer(204, Value::Null);
    visit.answer();
    let id = "sam".to_owned();
    assert_eq!(
        visit.asked[asked..],
        [Request::ProfileDeleted { id }, Request::GoBack]
    );
}

#[test]
fn a_deletion_that_fails_is_said() {
    let mut visit = shown(Some("sam"));
    visit.press("Delete profile");
    visit.is_slow = true;
    visit.answer_question(Told::Confirmed);
    visit.fail(ApiError::Unreadable);
    assert_eq!(visit.error(), Some("Failed to delete Sam"));
    assert_eq!(visit.screen.focused(), "Delete profile");
    assert!(visit.go_on(Key::Back));
    assert_eq!(visit.asked.last(), Some(&Request::GoBack));
}
