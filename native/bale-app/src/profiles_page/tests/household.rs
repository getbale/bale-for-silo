//! Managing the profiles, adding one, and the debug server's made-up household.

use super::*;

const TITLE: &str = "Enter this PIN to manage profiles";
const PICTURE: Option<&str> = Some("https://silo.example/parent.png");

fn edits(profile: Option<&str>) -> Request {
    Request::EditProfile {
        profile: profile.map(str::to_owned),
    }
}

/// Manage profiles, with the primary's PIN given.
fn managed() -> Picker {
    let mut visit = shown();
    visit.press("Manage profiles");
    assert_eq!(visit.asked, [pad("parent", "Parent", TITLE, PICTURE)]);
    visit.told(digits("1234"));
    assert_eq!(visit.asked[1..3], [Request::CheckingPin, Request::ClosePin]);
    visit
}

/// The page of a profile that was filled in is left for this one.
fn back_from_the_editor(visit: &mut Picker) {
    visit.leave();
    visit.asked.clear();
    visit.enter_as(attached(None));
}

fn assert_managed(visit: &Picker) {
    let content = visit.screen.content();
    assert_eq!(content.title, "Manage profiles");
    assert_eq!(content.subtitle, "Choose a profile to change it.");
    assert!(content.subtitle_secondary);
    assert_eq!(visit.screen.tiles(), ["Parent", "viewer", "Kids"]);
    assert_eq!(visit.screen.buttons(), ["Done"]);
    assert!(content.tiles.iter().all(|tile| tile.badge));
    assert_eq!(content.tiles[0].spoken, "Parent, PIN protected, Edit");
    assert!(visit.memory.household.is_managed());
}

fn assert_ended(visit: &Picker) {
    assert_eq!(visit.screen.content().title, "Who's watching?");
    assert_eq!(visit.screen.tiles().len(), 4);
    assert!(!visit.memory.household.is_managed());
}

#[test]
fn the_primary_profiles_pin_comes_before_managing() {
    let visit = managed();
    assert_managed(&visit);
    // It starts on the profile whose PIN it was, and the bar has a button for the way back.
    assert_eq!(visit.screen.focused(), "Parent");
    assert!(visit.has_asked(&Request::BackButton { shown: true }));
}

#[test]
fn a_primary_profile_without_a_pin_manages_at_once() {
    let mut visit = visit_of(Start::default(), vec![viewer_profile()]);
    visit.enter_as(attached(None));
    visit.asked.clear();
    visit.press("Manage profiles");
    assert_eq!(visit.asked[0], Request::BackButton { shown: true });
    assert_eq!(visit.screen.tiles(), ["viewer"]);
    // Managing starts on the profiles, not on the button.
    assert_eq!(visit.screen.focused(), "viewer");
}

#[test]
fn every_failed_check_for_managing_is_the_network() {
    let mut visit = shown();
    visit.press("Manage profiles");
    visit.is_slow = true;
    visit.told(digits("1234"));
    visit.fail(crate::failure_text::refused(403, None, None));
    let text = "Network error. Please try again.".to_owned();
    assert_eq!(visit.asked.last(), Some(&Request::RefusePin { text }));
    visit.library().proof = json!({ "valid": false });
    visit.told(digits("0000"));
    visit.answer();
    let text = "Wrong PIN. Try again.".to_owned();
    assert_eq!(visit.asked.last(), Some(&Request::RefusePin { text }));
    visit.told(Told::PinLeft);
    // On the primary's tile, not on Manage.
    assert_eq!(visit.screen.focused(), "Parent");
    assert_ended(&visit);
}

#[test]
fn done_and_back_end_managing() {
    let ends: [fn(&mut Picker); 2] = [
        |visit| visit.press("Done"),
        |visit| assert!(visit.go_on(Key::Back)),
    ];
    for end in ends {
        let mut visit = managed();
        visit.press("Kids");
        back_from_the_editor(&mut visit);
        visit.asked.clear();
        end(&mut visit);
        assert_ended(&visit);
        assert!(visit.has_asked(&Request::BackButton { shown: false }));
        assert!(!visit.has_asked(&Request::LeaveProfiles));
        assert!(visit.go_on(Key::Back));
        assert_eq!(visit.asked.last(), Some(&Request::LeaveProfiles));
    }
}

#[test]
fn focus_stays_on_the_profile_when_managing_ends_with_back() {
    let mut visit = managed();
    visit.go(Key::Right);
    visit.go_on(Key::Back);
    assert_eq!(visit.screen.focused(), "viewer");
    // Done is gone with it: its place goes to the first button.
    let mut visit = managed();
    visit.press("Done");
    assert_eq!(visit.screen.focused(), "Manage profiles");
}

#[test]
fn a_managed_profile_is_changed_and_focus_comes_back_to_it() {
    let mut visit = managed();
    visit.press("Kids");
    assert_eq!(visit.asked.last(), Some(&edits(Some("child"))));
    back_from_the_editor(&mut visit);
    assert_managed(&visit);
    assert_eq!(visit.screen.focused(), "Kids");
    // The profile was deleted: focus stays near its place.
    visit.press("Kids");
    visit.leave();
    visit.library().profiles.pop();
    visit.enter_as(attached(None));
    assert_eq!(visit.screen.tiles(), ["Parent", "viewer"]);
    assert_eq!(visit.screen.focused(), "viewer");
}

#[test]
fn managing_ends_when_the_page_is_left_for_another() {
    let mut visit = managed();
    visit.leave();
    assert!(!visit.memory.household.is_managed());
}

#[test]
fn managing_ends_when_nobody_can_manage_any_more() {
    let mut visit = managed();
    visit.press("viewer");
    visit.leave();
    visit.library().profiles.remove(0);
    visit.enter_as(attached(None));
    assert_eq!(visit.screen.content().title, "Who's watching?");
    assert_eq!(visit.screen.tiles(), ["viewer", "Kids"]);
    assert!(!visit.memory.household.is_managed());
}

#[test]
fn add_manages_only_until_the_new_profile_is_there() {
    let mut visit = shown();
    visit.press("Add profile");
    assert_eq!(visit.asked, [pad("parent", "Parent", TITLE, PICTURE)]);
    visit.told(digits("1234"));
    assert_eq!(visit.asked.last(), Some(&edits(None)));
    assert!(visit.memory.household.is_managed());
    back_from_the_editor(&mut visit);
    assert_ended(&visit);
    assert_eq!(visit.screen.focused(), "Add profile");
}

#[test]
fn leaving_the_pad_of_add_goes_to_the_primary_profile() {
    let mut visit = shown();
    visit.press("Add profile");
    visit.told(Told::PinLeft);
    assert_eq!(visit.screen.focused(), "Parent");
    // Nothing is left of Add when the profiles are managed next.
    visit.press("Manage profiles");
    visit.told(digits("1234"));
    assert_managed(&visit);
}

/// It goes on until Done or Back, whatever was cancelled before it.
#[test]
fn a_cancelled_add_does_not_end_the_managing_that_comes_after_it() {
    let mut visit = shown();
    visit.press("Add profile");
    visit.told(Told::PinLeft);
    visit.press("Manage profiles");
    visit.told(digits("1234"));
    for _ in 0..2 {
        visit.press("Kids");
        back_from_the_editor(&mut visit);
        assert_managed(&visit);
    }
    visit.press("Done");
    assert_ended(&visit);
}

#[test]
fn a_page_opened_to_add_a_profile_starts_with_that() {
    let start = Start {
        adds: true,
        ..Start::default()
    };
    let mut visit = visit_of(start, vec![parent(), viewer_profile()]);
    visit.enter_as(attached(None));
    let asks = pad("parent", "Parent", TITLE, PICTURE);
    assert_eq!(visit.asked.last(), Some(&asks));
    visit.told(digits("1234"));
    assert_eq!(visit.asked.last(), Some(&edits(None)));
    // Only the first time.
    back_from_the_editor(&mut visit);
    assert!(!visit.has_asked(&asks));

    let mut visit = visit_of(start, vec![parent(), viewer_profile()]);
    visit.library().limit = Some(2);
    visit.enter_as(attached(None));
    assert!(!visit.has_asked(&asks));
}

// ---- The preview

fn sample(opens_pad: bool) -> Picker {
    let start = Start {
        is_sample: true,
        opens_pad,
        ..Start::default()
    };
    let mut visit = visit_of(start, Vec::new());
    visit.enter_as(attached(Some("fixture-child")));
    visit
}

#[test]
fn a_preview_starts_managed_and_reaches_no_server() {
    let mut visit = sample(false);
    assert!(visit.requests().is_empty());
    assert_eq!(visit.screen.tiles(), ["Alex", "Sam", "Kids"]);
    assert_eq!(visit.screen.content().title, "Manage profiles");
    // It says nothing of the real account.
    assert_eq!(visit.screen.focused(), "Alex");
    let count = |request: &Request| matches!(request, Request::ProfileCount { .. });
    assert!(!visit.asked.iter().any(count));
    assert!(visit.go_on(Key::Back));
    assert_eq!(
        visit.screen.content().subtitle,
        "Signed in as Preview household"
    );
}

#[test]
fn a_preview_changes_nothing_of_the_signed_in_viewer() {
    let mut visit = sample(false);
    visit.go_on(Key::Back);
    visit.asked.clear();
    visit.press("Sam");
    let error = |visit: &Picker| visit.screen.content().error.clone();
    assert_eq!(
        error(&visit),
        "Preview selected Sam; signed-in profile unchanged."
    );
    assert_eq!(visit.asked, [Request::FocusPage]);
    visit.press("Sign out");
    assert_eq!(
        error(&visit),
        "Profile preview; signed-in session unchanged."
    );
    visit.press("Change account");
    assert_eq!(
        error(&visit),
        "Profile preview; signed-in server unchanged."
    );
    assert_eq!(visit.asked.len(), 1);
}

#[test]
fn a_preview_can_start_with_the_pin_pad() {
    let mut visit = sample(true);
    let Some(Request::AskPin { title, profile }) = visit.asked.last() else {
        panic!("no pad");
    };
    assert_eq!((*title, profile.name.as_str()), ("Enter your PIN", "Alex"));
    assert_eq!(visit.screen.content().title, "Who's watching?");
    visit.told(digits("0000"));
    let text = "Wrong PIN. Try again.".to_owned();
    assert_eq!(visit.asked.last(), Some(&Request::RefusePin { text }));
    visit.told(digits("1234"));
    let error = &visit.screen.content().error;
    assert_eq!(error, "Preview selected Alex; signed-in profile unchanged.");
}
