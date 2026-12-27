//! ProfileHomeLayoutTests.swift.

use super::*;
use crate::home_layout::config;
use crate::home_layout::next_append_position;
use crate::home_layout::tests::{added, counted, hidden, row, with_config};

fn of_a_section(id: &str, section_id: &str, hidden: bool) -> Override {
    Override {
        id: id.to_owned(),
        section_id: section_id.to_owned(),
        hidden,
        ..Override::default()
    }
}

fn of_an_added_row(id: &str, position: i64) -> Override {
    Override {
        id: id.to_owned(),
        position: Some(position),
        is_user_added: true,
        user_section_type: "collection".to_owned(),
        ..Override::default()
    }
}

fn unused() -> String {
    panic!("no id is needed");
}

/// Each change's section, or its own id when it has none, and its position.
fn placed(overrides: &[Override]) -> Vec<(&str, Option<i64>)> {
    let name = |entry| match saved_key(entry) {
        Key::Custom(id) | Key::Section(id) => id,
    };
    overrides
        .iter()
        .map(|entry| (name(entry), entry.position))
        .collect()
}

#[test]
fn hiding_a_servers_row_pins_no_position() {
    let read = [row("a", 0), row("b", 1)];
    let rows = [row("a", 0), hidden(row("b", 1))];
    let saved = overrides(&rows, &read, &[], counted());
    assert_eq!(saved, [of_a_section("new-1", "b", true)]);
}

#[test]
fn another_order_pins_every_position() {
    let read = [row("a", 0), row("b", 1)];
    let rows = [row("b", 1), row("a", 0)];
    let saved = overrides(&rows, &read, &[], counted());
    assert_eq!(placed(&saved), [("b", Some(0)), ("a", Some(1))]);
}

#[test]
fn an_added_row_is_saved_whole_and_pins_nothing_else() {
    let read = [row("a", 0)];
    let new = Row {
        section_type: "format_showcase".to_owned(),
        title: "Dolby Vision Picks".to_owned(),
        featured: true,
        item_limit: 30,
        ..with_config(added(row("mine", 1)), r#"{"format":"dolby_vision"}"#)
    };
    let saved = overrides(&[row("a", 0), new], &read, &[], unused);
    let expected = Override {
        id: "mine".to_owned(),
        position: Some(1),
        featured: Some(true),
        item_limit: Some(30),
        is_user_added: true,
        user_section_type: "format_showcase".to_owned(),
        user_title: "Dolby Vision Picks".to_owned(),
        user_config: Some(r#"{"format":"dolby_vision"}"#.to_owned()),
        ..Override::default()
    };
    assert_eq!(saved, [expected]);
    let config = saved[0].user_config.as_deref();
    let format = config::string_member(config, "format").unwrap();
    assert_eq!(format.as_deref(), Some("dolby_vision"));
}

#[test]
fn a_deleted_rows_change_is_left_out_and_a_removed_sections_is_kept() {
    let read = [row("a", 0), added(row("mine", 1))];
    let removed = Override {
        removed: true,
        ..of_a_section("gone", "sec-removed", false)
    };
    let saved = [of_an_added_row("mine", 1), removed.clone()];
    let kept = overrides(&[row("a", 0)], &read, &saved, unused);
    assert_eq!(kept, [removed]);
}

#[test]
fn an_added_row_after_a_hidden_one_pins_nothing_else() {
    let read = [row("a", 0), hidden(row("h", 1)), row("b", 2)];
    let mut rows = read.to_vec();
    rows.push(added(row("mine", 3)));
    let saved = [of_a_section("of-h", "h", true)];
    let changes = overrides(&rows, &read, &saved, unused);
    assert_eq!(placed(&changes), [("h", None), ("mine", Some(3))]);
    assert!(changes[0].hidden);
}

#[test]
fn deleting_a_row_leaves_the_others_positions() {
    let (a, b, c) = (row("a", 0), row("b", 2), row("c", 4));
    let (x, y) = (added(row("x", 1)), added(row("y", 3)));
    let read = [a.clone(), x, b.clone(), y.clone(), c.clone()];
    let saved = [of_an_added_row("x", 1), of_an_added_row("y", 3)];
    let kept = overrides(&[a, b, y, c], &read, &saved, unused);
    assert_eq!(placed(&kept), [("y", Some(3))]);
}

#[test]
fn an_added_row_comes_below_rows_with_gaps_between_their_positions() {
    let read = [row("a", 0), row("b", 10), row("c", 20)];
    let last = next_append_position(read.iter().map(|row| row.position));
    let mut rows = read.to_vec();
    rows.push(added(row("x", last)));
    let saved = overrides(&rows, &read, &[], unused);
    assert_eq!(placed(&saved), [("x", Some(21))]);
}

#[test]
fn an_added_row_moved_above_the_servers_orders_the_page() {
    let read = [row("a", 0), row("b", 10)];
    let rows = [row("a", 0), added(row("x", 11)), row("b", 10)];
    let saved = overrides(&rows, &read, &[], counted());
    let expected = [("a", Some(0)), ("x", Some(1)), ("b", Some(2))];
    assert_eq!(placed(&saved), expected);
}

#[test]
fn hiding_a_servers_row_keeps_the_position_of_an_added_one() {
    let read = [row("a", 0), added(row("mine", 10)), row("b", 20)];
    let mut rows = read.to_vec();
    rows[0].hidden = true;
    let saved = [of_an_added_row("mine", 10)];
    let changes = overrides(&rows, &read, &saved, counted());
    assert_eq!(placed(&changes), [("a", None), ("mine", Some(10))]);
    assert!(changes[0].hidden);
}

/// The server applies the last one too. One without an id gets it.
#[test]
fn the_last_saved_change_of_a_section_wins() {
    let read = [row("a", 0)];
    let rows = [hidden(row("a", 0))];
    let saved = [
        of_a_section("old", "a", true),
        of_a_section("new", "a", false),
    ];
    let kept = overrides(&rows, &read, &saved, unused);
    assert_eq!(kept, [of_a_section("new", "a", true)]);
    let without_id = [of_a_section("old", "a", true), of_a_section("", "a", false)];
    let kept = overrides(&rows, &read, &without_id, counted());
    assert_eq!(kept, [of_a_section("new-1", "a", true)]);
}

#[test]
fn a_saved_position_of_a_servers_row_keeps_the_page_ordered() {
    let read = [row("a", 0), row("b", 1)];
    let pinned = Override {
        position: Some(4),
        ..of_a_section("of-b", "b", false)
    };
    let changes = overrides(&read, &read, &[pinned], counted());
    assert_eq!(placed(&changes), [("a", Some(0)), ("b", Some(1))]);
}
