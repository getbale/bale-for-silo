use serde_json::{Value, json};

use super::*;
use crate::account_calls::profiles::Profile;
use crate::avatar_presets::batch;

mod recorded_forms;

fn text(text: &str) -> Option<String> {
    Some(text.to_owned())
}

fn ids(ids: &[&str]) -> Vec<Option<String>> {
    ids.iter().map(|id| text(id)).collect()
}

fn member(id: &str, name: &str) -> Member {
    Member {
        profile: Profile {
            id: text(id),
            name: text(name),
            ..Profile::default()
        },
        picture: None,
    }
}

fn named(name: &str) -> ProfileForm {
    ProfileForm {
        name: name.to_owned(),
        ..ProfileForm::default()
    }
}

fn json_of(body: &str) -> Value {
    serde_json::from_str(body).unwrap()
}

#[test]
fn a_new_profile_has_the_first_picture_and_no_limits() {
    let form = named("New");
    assert_eq!(form.style(), "fun-emoji");
    assert!(!form.access.is_child() && form.access.has_all_libraries());
    let expected = json!({ "name": "New", "avatar": "preset:dicebear:fun-emoji:pepper-pebble" });
    assert_eq!(json_of(&form.creation()), expected);
}

#[test]
fn a_name_is_compared_without_its_spaces_and_case() {
    let others = [member("1", "Alice")];
    for (name, problem) in [
        ("", Some("Profile name is required")),
        ("  ", Some("Profile name is required")),
        ("  ALICE ", Some("A profile with this name already exists")),
        ("Bob", None),
    ] {
        assert_eq!(named(name).problem(&others, None), problem, "{name:?}");
    }
}

#[test]
fn a_profile_may_keep_its_own_name_but_not_take_anothers() {
    let all = [member("1", "Alice"), member("2", "Bob")];
    let mut form = ProfileForm::of(&all[0]);
    assert_eq!(form.problem(&all, None), None);
    form.name = "bob".to_owned();
    let taken = Some("A profile with this name already exists");
    assert_eq!(form.problem(&all, None), taken);
}

#[test]
fn a_new_pin_has_four_digits() {
    let mut form = named("New");
    form.set_pin("a12b3");
    assert!(form.has_pin());
    assert_eq!(form.problem(&[], None), Some("PIN must be 4 digits"));
    form.set_pin("a12b3456");
    assert_eq!(json_of(&form.creation())["pin"], "1234");
    assert_eq!(form.problem(&[], None), None);
    form.remove_pin();
    assert!(!form.has_pin());
    assert!(json_of(&form.creation()).get("pin").is_none());
}

#[test]
fn a_changed_pin_is_sent_a_removed_one_is_null_and_any_other_is_left_out() {
    for (had_pin, removes, digits, sent) in [
        (true, false, "", None),
        (true, true, "", Some(Value::Null)),
        (false, true, "", None),
        (false, false, "", None),
        (true, false, "4321", Some(json!("4321"))),
        (false, true, "1234", Some(json!("1234"))),
    ] {
        let mut alice = member("1", "Alice");
        alice.profile.has_pin = Some(had_pin);
        let mut form = ProfileForm::of(&alice);
        if removes {
            form.remove_pin();
        }
        form.set_pin(digits);
        assert_eq!(form.problem(&[], None), None);
        let change = json_of(&form.change(None));
        assert_eq!(change.get("pin"), sent.as_ref(), "{had_pin} {digits}");
    }
}

#[test]
fn an_empty_entry_leaves_a_profiles_pin() {
    let mut alice = member("1", "Alice");
    alice.profile.has_pin = Some(true);
    let mut form = ProfileForm::of(&alice);
    form.set_pin("");
    assert!(form.has_pin());
    form.set_pin("12");
    assert_eq!(form.problem(&[], None), Some("PIN must be 4 digits"));
}

#[test]
fn a_style_and_a_picture_make_the_avatar() {
    let mut form = named("  Alice & Bob ");
    form.select_style("initials");
    assert_eq!(form.avatar(), "preset:dicebear:initials:Alice & Bob");
    form.name = " ".to_owned();
    assert_eq!(form.avatar(), "preset:dicebear:initials:You");
    form.select_style("identicon");
    let first = form.avatar();
    assert_eq!(first, batch("identicon", 0)[0].reference());
    let chosen = &batch("identicon", 1)[7];
    form.select_picture(chosen, 1);
    assert_eq!((form.batch(), form.avatar()), (1, chosen.reference()));
    assert!(form.picture() == chosen.picture());
    form.select_style("bottts-neutral");
    assert_eq!(form.batch(), 0);
    assert_eq!(form.avatar(), batch("bottts-neutral", 0)[0].reference());
}

#[test]
fn a_profiles_own_picture_stays_until_another_is_chosen() {
    let own = Address::web("https://silo.example/stored.png");
    for avatar in [
        "upload:stored",
        "preset:legacy",
        "preset:dicebear:identicon:stored",
    ] {
        let mut alice = member("1", "Alice");
        alice.profile.avatar = text(avatar);
        alice.picture = own.clone();
        let mut form = ProfileForm::of(&alice);
        assert_eq!(form.avatar(), avatar);
        assert!(form.picture() == own);
        form.select_style("pixel-art-neutral");
        assert_ne!(form.avatar(), avatar);
        assert!(form.picture() != own && form.picture().is_some());
    }
}

#[test]
fn a_picture_without_an_address_is_no_picture() {
    let mut alice = member("1", "Alice");
    alice.profile.avatar = text("upload:stored");
    assert!(ProfileForm::of(&alice).picture().is_none());
}

#[test]
fn the_tint_follows_the_name_and_the_avatar() {
    let mut form = named("A");
    let first = form.tint();
    assert_eq!(first, preview_tint("A", &form.avatar()));
    form.name = "B".to_owned();
    assert_ne!(form.tint(), first);
}

#[test]
fn a_child_gets_limits_that_go_when_it_is_none_any_more() {
    let mut access = Access::default();
    access.set_child(true);
    assert!(access.is_child() && !access.has_all_libraries());
    assert_eq!(access.rating(), Some("PG"));
    assert!(access.limits.needs_library(None, None));
    access.toggle_library("1");
    assert!(!access.limits.needs_library(None, None));
    access.set_child(false);
    assert!(access == Access::default());
}

#[test]
fn a_child_keeps_the_limits_that_were_chosen() {
    let mut access = Access::default();
    access.set_rating(None);
    access.allow_all_libraries();
    access.set_child(true);
    assert!(access.is_child() && access.has_all_libraries());
    assert_eq!(access.rating(), None);
}

#[test]
fn libraries_are_turned_on_and_off_one_by_one() {
    let mut access = Access::default();
    access.toggle_library("1");
    access.toggle_library("2");
    assert!(!access.has_all_libraries() && access.allows("1") && access.allows("2"));
    access.toggle_library("1");
    assert!(!access.allows("1"));
    // Those that were on stay on when all of them are not wanted any more.
    access.allow_all_libraries();
    access.toggle_library("2");
    assert!(!access.has_all_libraries() && access.allows("2"));
}

#[test]
fn a_change_sends_only_the_limits_that_changed() {
    let mut alice = member("1", "Alice");
    alice.profile.max_content_rating = text("TV-Y7");
    alice.profile.library_restrictions_enabled = Some(true);
    alice.profile.allowed_library_ids = Some(ids(&["gone"]));
    alice.profile.avatar = text("upload:stored");
    alice.profile.quality_preference = text("1080p");
    alice.profile.subtitle_mode = text("off");
    let mut form = ProfileForm::of(&alice);
    let known = ids(&["1"]);
    assert_eq!(form.problem(&[], Some(&known)), None);
    let expected = json!({
        "name": "Alice", "avatar": "upload:stored", "is_child": false,
        "quality_preference": "1080p", "subtitle_mode": "off",
    });
    assert_eq!(json_of(&form.change(None)), expected);
    form.access.toggle_library("1");
    let change = json_of(&form.change(Some(&known)));
    assert_eq!(change["allowed_library_ids"], json!(["1"]));
    form.access.set_rating(None);
    form.access.allow_all_libraries();
    let change = json_of(&form.change(None));
    assert_eq!(change.get("max_content_rating"), Some(&Value::Null));
    assert_eq!(change["library_restrictions_enabled"], false);
    assert_eq!(change["allowed_library_ids"], json!([]));
    form.access.set_rating(text("R"));
    assert_eq!(json_of(&form.change(None))["max_content_rating"], "R");
}

#[test]
fn a_new_profiles_limits_are_sent_in_order() {
    let mut form = named("New");
    form.access.set_child(true);
    form.access.toggle_library("b");
    form.access.toggle_library("a");
    let creation = json_of(&form.creation());
    assert_eq!(creation["is_child"], true);
    assert_eq!(creation["max_content_rating"], "PG");
    assert_eq!(creation["library_restrictions_enabled"], true);
    assert_eq!(creation["allowed_library_ids"], json!(["a", "b"]));
}

#[test]
fn a_changed_choice_has_a_library_that_exists() {
    let mut form = named("New");
    form.access.toggle_library("gone");
    // A list that isn't known is not an empty one.
    assert_eq!(form.problem(&[], None), None);
    let known = ids(&["1"]);
    let missing = Some("Select at least one library for this profile.");
    assert_eq!(form.problem(&[], Some(&known)), missing);
    form.access.toggle_library("1");
    assert_eq!(form.problem(&[], Some(&known)), None);
}
