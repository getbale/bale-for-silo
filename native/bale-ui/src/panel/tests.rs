//! The panel's focus, and the window of a list too long for it: the UI generator's numbers
//! (docs/ui/ui-layout-overlays.py).

use super::*;

fn row(label: &str, value: Option<&str>, enabled: bool) -> Row {
    Row {
        label: label.into(),
        value: value.map(Into::into),
        drill_in: false,
        selected: false,
        enabled,
        ..Row::default()
    }
}

#[test]
fn keep_holds_focus_and_scroll_over_updated_rows() {
    let rows: Vec<Row> = (0..6).map(|i| row(&format!("R{i}"), None, true)).collect();
    let content = Content {
        rows: rows.clone(),
        capped: true,
        rows_height: 140.0,
        ..Content::default()
    };
    let mut state = PanelState::default();
    state.set(&rows, 0);
    for _ in 0..4 {
        state.apply(Action::Down, &rows);
    }
    let before = state.viewport(&content);
    let mut updated = rows.clone();
    updated[4].selected = true;
    updated[2].muted = true;
    state.keep(&updated);
    assert_eq!(state.at(), 4);
    let after = state.viewport(&Content {
        rows: updated,
        ..content.clone()
    });
    assert_eq!(before, after);

    // Fewer rows: clamps; a disabled row moves to the nearest enabled one.
    let mut short: Vec<Row> = rows[..3].to_vec();
    short[2].enabled = false;
    state.keep(&short);
    assert_eq!(state.at(), 1);
}

#[test]
fn muted_rows_stay_focusable_and_choosable() {
    let mut rows = vec![row("Clear", None, true), row("Reset", None, true)];
    rows[1].muted = true;
    let mut state = PanelState::default();
    state.set(&rows, 0);
    assert_eq!(state.apply(Action::Down, &rows), Move::Moved);
    assert_eq!(state.apply(Action::Select, &rows), Move::Choose(1));
}

#[test]
fn navigation_skips_disabled_and_stops_at_ends() {
    let rows = vec![
        row("A", None, true),
        row("B", None, false),
        row("C", None, true),
    ];
    let mut state = PanelState::default();
    state.set(&rows, 0);
    assert_eq!(state.at(), 0);
    assert_eq!(state.apply(Action::Up, &rows), Move::Nothing);
    assert_eq!(state.apply(Action::Left, &rows), Move::Nothing);
    assert_eq!(state.apply(Action::Right, &rows), Move::Nothing);
    assert_eq!(state.apply(Action::Down, &rows), Move::Moved);
    assert_eq!(state.at(), 2);
    assert_eq!(state.apply(Action::Down, &rows), Move::Nothing);
    assert_eq!(state.apply(Action::Select, &rows), Move::Choose(2));
    assert_eq!(state.apply(Action::Up, &rows), Move::Moved);
    assert_eq!(state.at(), 0);
    assert_eq!(state.apply(Action::Back, &rows), Move::Back);
}

#[test]
fn headings_take_space_without_taking_focus() {
    let content = Content {
        rows: vec![
            Row {
                heading: true,
                ..row("Recipes", None, true)
            },
            row("Recent", None, true),
            Row {
                heading: true,
                ..row("Collections", None, true)
            },
            row("Favourites", None, true),
        ],
        ..Content::default()
    };
    let mut state = PanelState::default();
    state.set(&content.rows, 0);
    assert_eq!(state.at(), 1);
    assert_eq!(content.row_height(0), content.group_h);
    assert_eq!(state.apply(Action::Down, &content.rows), Move::Moved);
    assert_eq!(state.apply(Action::Select, &content.rows), Move::Choose(3));
    assert_eq!(state.apply(Action::Up, &content.rows), Move::Moved);
    assert_eq!(state.at(), 1);
}

#[test]
fn initial_focus_falls_back_when_disabled() {
    let rows = vec![row("A", None, false), row("B", None, true)];
    let mut state = PanelState::default();
    state.set(&rows, 0);
    assert_eq!(state.at(), 1);
}

#[test]
fn capped_viewport_scrolls_with_half_row_hints() {
    let rows: Vec<Row> = (0..6)
        .map(|i| row(&format!("Item {i}"), None, true))
        .collect();
    let content = Content {
        rows: rows.clone(),
        capped: true,
        rows_height: 140.0, // fits 3 rows (120) + 1 half-row hint (20)
        one_line_h: 40.0,
        two_line_h: 48.0,
        ..Content::default()
    };
    let mut state = PanelState::default();
    state.set(&rows, 0);
    let vp0 = state.viewport(&content);
    assert_eq!(vp0.first_row, 0);
    assert!(!vp0.show_above);
    assert!(vp0.show_below);
    assert_eq!(vp0.hint_below, 20.0);

    // Move down to row 3: should scroll so row 3 is visible and show_above becomes true.
    for _ in 0..3 {
        state.apply(Action::Down, &rows);
    }
    let vp3 = state.viewport(&content);
    assert!(vp3.first_row >= 1);
    assert!(vp3.show_above);
    assert_eq!(vp3.hint_above, 20.0);
    assert!(vp3.show_below);
}

#[test]
fn accessible_name_joins_label_value_and_selected() {
    let r = Row {
        label: "English".into(),
        value: Some("Dolby Atmos · 7.1".into()),
        drill_in: false,
        selected: true,
        enabled: true,
        ..Row::default()
    };
    assert_eq!(r.accessible_name(), "English, Dolby Atmos · 7.1, Selected");
}

/// A menu over a button of a title's page that has too many rows, whose heights the drawing works out itself.
fn long_list(details: &[bool], rows_height: f32) -> Content {
    let value = |has_details: bool| has_details.then_some("Details");
    Content {
        rows: details
            .iter()
            .map(|&has| row("Row", value(has), true))
            .collect(),
        capped: true,
        rows_height,
        ..Content::default()
    }
}

/// The window's first row, offset, height and hints, with the focus on a row and a window that began at another.
fn window(content: &Content, previous_first: usize, focused: usize) -> (usize, [f32; 4]) {
    let mut state = PanelState {
        at: focused,
        first_row: previous_first,
    };
    let window = state.viewport(content);
    assert_eq!(window.show_above, window.hint_above > 0.0);
    assert_eq!(window.show_below, window.hint_below > 0.0);
    assert_eq!(state.first_row(), window.first_row);
    let (offset, height) = (window.offset, window.height);
    (
        window.first_row,
        [offset, height, window.hint_above, window.hint_below],
    )
}

#[test]
fn a_long_lists_window_moves_with_the_focus_and_keeps_hints_on_cut_edges() {
    let list = long_list(&[false; 14], 180.0);
    assert_eq!(window(&list, 0, 0), (0, [0.0, 180.0, 0.0, 20.0]));
    assert_eq!(window(&list, 0, 4), (2, [60.0, 160.0, 20.0, 20.0]));
    assert_eq!(window(&list, 2, 5), (3, [100.0, 160.0, 20.0, 20.0]));
    assert_eq!(window(&list, 3, 10), (8, [300.0, 160.0, 20.0, 20.0]));
    assert_eq!(window(&list, 8, 13), (10, [380.0, 180.0, 20.0, 0.0]));
    assert_eq!(window(&list, 10, 9), (9, [340.0, 160.0, 20.0, 20.0]));
}

/// The generator's `o-subs-long-top` and `o-subs-long-mid`: Off, then 13 tracks with details.
#[test]
fn a_hint_is_half_of_the_row_it_cuts() {
    let mut details = [true; 14];
    details[0] = false;
    let list = long_list(&details, 208.0);
    assert_eq!(window(&list, 0, 0), (0, [0.0, 208.0, 0.0, 24.0]));
    assert_eq!(window(&list, 5, 7), (5, [208.0, 192.0, 24.0, 24.0]));
    // The one-line row cut above leaves less than a row of two lines.
    assert_eq!(window(&list, 1, 1), (1, [20.0, 188.0, 20.0, 24.0]));
    assert_eq!(window(&list, 0, 4), (2, [64.0, 192.0, 24.0, 24.0]));
    // The last row has no hint below it, and Up comes back row by row.
    assert_eq!(window(&list, 5, 13), (11, [496.0, 168.0, 24.0, 0.0]));
    assert_eq!(window(&list, 11, 10), (10, [448.0, 192.0, 24.0, 24.0]));
    assert_eq!(window(&list, 11, 0), (0, [0.0, 208.0, 0.0, 24.0]));
}

/// The generator's `o-more`: three playback rows with values, then two actions.
#[test]
fn a_short_list_that_just_does_not_fit_scrolls_to_its_end() {
    let list = long_list(&[true, true, true, false, false], 204.0);
    assert_eq!(window(&list, 0, 0), (0, [0.0, 204.0, 0.0, 20.0]));
    assert_eq!(window(&list, 0, 4), (1, [24.0, 200.0, 24.0, 0.0]));

    let fits = Content {
        capped: false,
        divider_before: 2,
        gap_s: 8.0,
        ..long_list(&[true, true, false, false], 184.0)
    };
    assert_eq!(window(&fits, 0, 3), (0, [0.0, 184.0, 0.0, 0.0]));
}
