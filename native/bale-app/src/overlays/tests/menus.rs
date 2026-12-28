use ui::input::Action;
use ui::panel::Content;

use super::*;
use crate::host::{Menu, MenuRow};
use crate::test_spec::Tokens;

fn row(title: &str) -> MenuRow {
    MenuRow {
        title: title.into(),
        ..MenuRow::default()
    }
}

fn detailed(title: &str) -> MenuRow {
    MenuRow {
        value: Some("As recorded".into()),
        ..row(title)
    }
}

fn heading(title: &str) -> MenuRow {
    MenuRow {
        heading: true,
        ..row(title)
    }
}

fn disabled(title: &str) -> MenuRow {
    MenuRow {
        disabled: true,
        ..row(title)
    }
}

fn menu(rows: impl IntoIterator<Item = MenuRow>) -> Menu {
    Menu {
        title: Some("Sort by".into()),
        rows: rows.into_iter().collect(),
        ..Menu::default()
    }
}

fn three() -> Menu {
    menu([row("Title"), row("Year"), row("Rating")])
}

fn opened(steps: &[Step]) -> Content {
    let [Step::OpenMenu { content, .. }] = steps else {
        panic!("{steps:?}");
    };
    (**content).clone()
}

/// Opens it for [`PAGE`], with the focus in it.
fn opens(layer: &mut Overlays, menu: Menu) -> (u64, Content) {
    let name = menu.title.clone().unwrap_or("Card actions".into());
    let (number, steps) = asks(layer, PAGE, Request::ShowMenu(menu));
    let content = opened(&steps);
    is_drawn(layer, number, &name);
    (number, content)
}

fn answers(layer: &mut Overlays, request: Request) -> Vec<Step> {
    asks(layer, PAGE, request).1
}

fn chooses(layer: &mut Overlays, number: u64, index: usize) -> Vec<Step> {
    layer.step(Event::Chosen { number, index })
}

const COULD_NOT_OPEN: &str = "This couldn't open";

fn says_it_could_not_open(layer: &Overlays) -> bool {
    layer
        .toast()
        .is_some_and(|(toast, _)| toast.title == COULD_NOT_OPEN)
}

#[test]
fn a_menu_opens_under_the_title_lines_pills() {
    let (_, content) = opens(&mut layer(), three());
    assert_eq!(content.title, "Sort by");
    assert!(content.show_header && !content.capped && !content.drill_in);
    assert_eq!((content.scrim, content.accent), (0.4, ACCENT));
    let [left, top, width, height] = content.panel;
    let tokens = &*super::super::layout::TOKENS;
    assert_eq!(left + width, tokens.content_right as f32);
    let under = tokens.info_box.logo.bottom + tokens.gap_small;
    assert_eq!(top, under as f32);
    assert_eq!(content.rows_height, 3.0 * content.one_line_h);
    let around = 2.0 * content.pad + content.header_h;
    assert_eq!(height, content.rows_height + around);
}

/// ui-components.md B.3 items 3 and 4.
#[test]
fn a_menu_has_the_specs_sizes_and_scrim() {
    let tokens = Tokens::xbox();
    let (_, content) = opens(&mut layer(), three());
    let menu = |name: &str| tokens.number(&format!("/pages/menu/{name}"));
    assert_eq!(content.scrim, tokens.number("/colors/scrim/menu/alpha"));
    let [left, _, width, _] = content.panel;
    assert_eq!((left, width), (menu("left"), menu("width")));
    assert_eq!(content.pad, menu("padding"));
    assert_eq!(width - 2.0 * content.pad, menu("inner_width"));
    assert_eq!(content.header_h, menu("header_height"));
    assert_eq!(content.header_top, tokens.number("/tokens/gap/S") / 2.0);
    assert_eq!(content.radius, tokens.number("/tokens/radius/panel"));
    let heights = [content.one_line_h, content.two_line_h];
    let expected = ["menu_row_height", "menu_detail_row_height"];
    assert_eq!(
        heights,
        expected.map(|name| tokens.number(&format!("/tokens/{name}")))
    );
}

/// The Calendar's filter: its bottom decides, wherever the shell's bar is.
#[test]
fn a_menu_under_a_button_of_the_page_starts_one_gap_below_it() {
    let filter = Menu {
        title: None,
        anchor: Some([700.0, 100.0, 120.0, 36.0]),
        ..three()
    };
    let (_, content) = opens(&mut layer(), filter);
    assert_eq!(content.panel[1], 136.0 + content.gap_s);
    assert!(!content.show_header);
    assert_eq!(content.title, "");
}

#[test]
fn a_rows_value_makes_it_two_lines_and_a_blank_one_does_not() {
    let blank = MenuRow {
        value: Some(" ".into()),
        ..row("Year")
    };
    let (_, content) = opens(&mut layer(), menu([detailed("Audio"), blank]));
    assert_eq!(content.rows[0].value.as_deref(), Some("As recorded"));
    assert_eq!(content.rows[1].value, None);
    let rows = content.two_line_h + content.one_line_h;
    assert_eq!(content.rows_height, rows);
    assert!(content.two_line_h > content.one_line_h);
}

#[test]
fn a_row_keeps_everything_that_the_page_says_of_it() {
    let every = MenuRow {
        title: "Reset".into(),
        value: Some("All".into()),
        selected: true,
        muted: true,
        heading: false,
        destructive: true,
        drill_in: true,
        disabled: false,
    };
    let (_, content) = opens(
        &mut layer(),
        menu([every, heading("Hidden"), disabled("Off")]),
    );
    let [every, heading, disabled] = &content.rows[..] else {
        panic!("{content:?}");
    };
    assert!(every.selected && every.muted && every.destructive && every.drill_in);
    assert!(every.enabled && !every.heading);
    assert!(heading.heading && heading.enabled && !disabled.enabled);
}

/// ui-pages.md B.2 item 8: beside the rows, inside the list's band, without a scrim.
#[test]
fn customize_homes_options_lie_beside_their_row() {
    for (top, starts_at) in [(0.0, 162.5), (300.0, 300.0), (1000.0, 345.0)] {
        let options = Menu {
            title: None,
            beside_rows: Some(top),
            ..three()
        };
        let (_, content) = opens(&mut layer(), options);
        let [left, at, width, height] = content.panel;
        let right = super::super::layout::TOKENS.content_right as f32;
        assert_eq!((left + width, width), (right, 240.0));
        assert_eq!(at, starts_at);
        assert!(at + height <= 481.0);
        assert_eq!((content.scrim, content.pad), (0.0, content.gap_s));
        assert_eq!(content.one_line_h, 40.0);
    }
}

#[test]
fn a_list_too_long_for_its_place_is_capped_and_has_its_count() {
    let rows: Vec<MenuRow> = (0..40).map(|year| row(&year.to_string())).collect();
    for beside_rows in [None, Some(200.0)] {
        let long = Menu {
            title: None,
            rows: rows.clone(),
            beside_rows,
            ..Menu::default()
        };
        let (_, content) = opens(&mut layer(), long);
        assert!(content.capped && content.show_header);
        assert!(content.rows_height < 40.0 * content.one_line_h);
        let bottom = content.panel[1] + content.panel[3];
        assert!(bottom <= super::super::layout::TOKENS.safe_bottom as f32);
    }
}

#[test]
fn the_page_says_which_row_has_focus_unless_it_cannot_be_chosen() {
    let rows = || [heading("Show"), disabled("All"), row("Mine"), row("New")];
    for (asked, focus) in [(3, 3), (0, 2), (1, 2), (9, 2)] {
        let menu = Menu {
            focus: asked,
            ..menu(rows())
        };
        let (_, content) = opens(&mut layer(), menu);
        assert_eq!(content.focus, focus, "{asked}");
    }
}

#[test]
fn a_choice_is_the_pages_and_the_menu_stays_until_it_says_so() {
    let mut layer = layer();
    let (number, _) = opens(
        &mut layer,
        menu([row("Title"), disabled("Year"), heading("More")]),
    );
    let chosen = [tells(Told::MenuChosen { row: 0 })];
    assert_eq!(chooses(&mut layer, number, 0), chosen);
    for not_a_choice in [1, 2, 3] {
        assert_eq!(chooses(&mut layer, number, not_a_choice), []);
    }
    assert!(layer.is_open());
    assert_eq!(answers(&mut layer, Request::CloseMenu), closes_with([]));
    assert_eq!(answers(&mut layer, Request::CloseMenu), []);
    assert_eq!(chooses(&mut layer, number, 0), []);
}

#[test]
fn back_is_the_pages_when_the_key_is_let_go() {
    for key in [ESCAPE, B, BACKSPACE] {
        let mut layer = layer();
        opens(&mut layer, three());
        // It is held from before.
        assert_eq!(repeats(&mut layer, key), (true, vec![]));
        assert_eq!(up(&mut layer, key), (true, vec![]));
        assert_eq!(down(&mut layer, key), (true, vec![]));
        assert_eq!(up(&mut layer, key), (true, vec![tells(Told::MenuBack)]));
        assert!(layer.is_open());
    }
    let mut layer = layer();
    opens(&mut layer, three());
    assert_eq!(layer.back(), (true, vec![tells(Told::MenuBack)]));
}

#[test]
fn a_level_takes_the_menus_place_and_back_leads_to_the_row_it_came_from() {
    let mut layer = layer();
    let (first, _) = opens(&mut layer, three());
    let level = Menu {
        title: Some("Year".into()),
        drill_in: true,
        ..three()
    };
    let (second, steps) = asks(&mut layer, PAGE, Request::ShowMenu(level));
    // The focus stays in the layer.
    assert!(opened(&steps).drill_in);
    is_drawn(&mut layer, second, "Year");
    assert_eq!(chooses(&mut layer, first, 0), [], "the old one is gone");
    down(&mut layer, ESCAPE);
    assert_eq!(up(&mut layer, ESCAPE).1, [tells(Told::MenuBack)]);
    let back = Menu {
        focus: 1,
        ..three()
    };
    let (_, content) = opens(&mut layer, back);
    assert_eq!(content.focus, 1);
}

#[test]
fn left_leads_back_from_a_level_and_out_of_a_menu_that_says_so() {
    for (drill_in, closes_on_left) in [(true, false), (false, true)] {
        let mut layer = layer();
        let level = Menu {
            drill_in,
            closes_on_left,
            ..three()
        };
        opens(&mut layer, level);
        let left = vec![tells(Told::MenuLeft)];
        assert_eq!(down(&mut layer, LEFT), (true, left));
        assert_eq!(repeats(&mut layer, LEFT), (true, vec![]));
        assert_eq!(up(&mut layer, LEFT), (true, vec![]));
    }
    // Elsewhere it is the drawing's, which does nothing with it.
    let mut layer = layer();
    opens(&mut layer, three());
    let press = vec![Step::Press(Action::Left)];
    assert_eq!(down(&mut layer, LEFT), (true, press));
}

#[test]
fn directions_and_select_are_the_drawings_and_no_other_key_leaves() {
    let mut layer = layer();
    let (number, _) = opens(&mut layer, three());
    for (key, action) in [
        (UP, Action::Up),
        (DOWN, Action::Down),
        (ENTER, Action::Select),
    ] {
        assert_eq!(down(&mut layer, key), (true, vec![Step::Press(action)]));
    }
    assert_eq!(down(&mut layer, TAB), (true, vec![]));
    let name = "Year, Selected".to_owned();
    let focused = Event::Focused {
        number,
        index: 1,
        name: name.clone(),
    };
    assert_eq!(layer.step(focused), [Step::Focused { index: 1, name }]);
}

/// Select that opened the menu is still held: it chooses nothing in it.
#[test]
fn a_select_held_from_before_chooses_nothing() {
    let mut layer = layer();
    opens(&mut layer, three());
    assert_eq!(repeats(&mut layer, ENTER), (true, vec![]));
    assert_eq!(up(&mut layer, ENTER), (true, vec![]));
}

#[test]
fn the_rows_change_and_the_focus_stays() {
    let mut layer = layer();
    opens(&mut layer, three());
    let mut rows = three().rows;
    rows[2].selected = true;
    let steps = answers(&mut layer, Request::UpdateMenu { rows });
    let [Step::DrawMenu(content)] = &steps[..] else {
        panic!("{steps:?}");
    };
    assert!(content.rows[2].selected);
    // Another number of rows is another menu.
    let rows = vec![row("Title")];
    assert_eq!(answers(&mut layer, Request::UpdateMenu { rows }), []);
    answers(&mut layer, Request::CloseMenu);
    let rows = three().rows;
    assert_eq!(answers(&mut layer, Request::UpdateMenu { rows }), []);
}

// ---- A menu over a button of a title's page

const BUTTON: [f32; 4] = [0.5, 0.375, 0.04, 0.04];

fn more() -> Menu {
    Menu {
        button: Some(3),
        divider_before: 2,
        ..three()
    }
}

fn finds(layer: &mut Overlays, number: u64, place: Option<[f32; 4]>) -> Vec<Step> {
    layer.step(Event::Button { number, place })
}

#[test]
fn a_menu_over_a_button_ends_level_with_it() {
    let mut layer = layer();
    let (number, steps) = asks(&mut layer, PAGE, Request::ShowMenu(more()));
    assert_eq!(steps, [Step::FindButton { number, button: 3 }]);
    assert!(!layer.is_open());
    let content = opened(&finds(&mut layer, number, Some(BUTTON)));
    let bottom = content.panel[1] + content.panel[3];
    assert!((bottom - 0.415 * 960.0).abs() <= 0.5, "{content:?}");
    assert_eq!(content.divider_before, 2);
    // The line takes room between the rows.
    let rows = 3.0 * content.one_line_h + content.gap_s;
    assert_eq!(content.rows_height, rows);
}

#[test]
fn a_menu_over_a_button_moves_with_it_when_the_window_changes() {
    let mut layer = layer();
    let (number, _) = asks(&mut layer, PAGE, Request::ShowMenu(more()));
    finds(&mut layer, number, Some(BUTTON));
    let window = Window {
        width: 1000.0,
        ..WINDOW
    };
    let resized = layer.step(Event::Window(window));
    let find = Step::FindButton { number, button: 3 };
    assert_eq!(resized, [Step::Resize(window), find]);
    let moved = finds(&mut layer, number, Some(BUTTON));
    let [Step::DrawMenu(content)] = &moved[..] else {
        panic!("{moved:?}");
    };
    let bottom = content.panel[1] + content.panel[3];
    assert!((bottom - 0.415 * 1000.0).abs() <= 0.5);
    // Its button is out of sight for now: it stays where it is.
    assert_eq!(finds(&mut layer, number, None), []);
}

#[test]
fn another_menu_stays_where_it_is_when_the_window_changes() {
    let mut layer = layer();
    opens(&mut layer, three());
    let window = Window {
        scale: 1.0,
        ..WINDOW
    };
    let resized = layer.step(Event::Window(window));
    assert_eq!(resized, [Step::Resize(window)]);
}

#[test]
fn a_button_without_a_place_opens_nothing() {
    let mut layer = layer();
    let (number, _) = asks(&mut layer, PAGE, Request::ShowMenu(more()));
    let failed = [tells(Told::MenuFailed)];
    assert_eq!(finds(&mut layer, number, None), failed);
    assert!(!layer.is_open() && layer.toast().is_none());
    assert_eq!(finds(&mut layer, number, Some(BUTTON)), []);
}

#[test]
fn a_menu_that_waits_for_its_button_goes_with_its_page() {
    let mut layer = layer();
    let (number, _) = asks(&mut layer, PAGE, Request::ShowMenu(more()));
    assert_eq!(layer.step(Event::PageLeft(OTHER_PAGE)), []);
    assert_eq!(layer.step(Event::PageLeft(PAGE)), []);
    assert_eq!(finds(&mut layer, number, Some(BUTTON)), []);
}

// ---- What ends it

/// behavior-spec ST-6a: no second way to draw it, and the focus stays on what opened it.
#[test]
fn a_menu_that_cannot_be_drawn_says_so_and_the_page_hears_it() {
    let mut layer = layer();
    let (number, _) = asks(&mut layer, PAGE, Request::ShowMenu(three()));
    let is_drawn = false;
    let steps = layer.step(Event::Drawn { number, is_drawn });
    assert_eq!(steps[..3], closes_with([]));
    assert_eq!(steps.last(), Some(&tells(Told::MenuFailed)));
    assert!(says_it_could_not_open(&layer) && !layer.is_open());
}

#[test]
fn a_menu_without_rows_does_not_open() {
    let mut layer = layer();
    let steps = answers(&mut layer, Request::ShowMenu(menu([])));
    assert_eq!(steps.last(), Some(&tells(Told::MenuFailed)));
    let opens = |step: &Step| matches!(step, Step::OpenMenu { .. });
    assert!(!steps.iter().any(opens));
    assert!(says_it_could_not_open(&layer) && !layer.is_open());
}

#[test]
fn a_menu_goes_with_its_page_and_only_with_that() {
    let mut layer = layer();
    opens(&mut layer, three());
    assert_eq!(asks(&mut layer, OTHER_PAGE, Request::CloseMenu).1, []);
    assert_eq!(layer.step(Event::PageLeft(OTHER_PAGE)), []);
    let gone = [Step::Erase, Step::Closed];
    assert_eq!(layer.step(Event::PageLeft(PAGE)), gone);
}

/// A page closes its menu before it asks; if it didn't, the question has the keys and the menu doesn't come back.
#[test]
fn a_question_takes_the_menus_place() {
    let mut layer = layer();
    let (number, _) = opens(&mut layer, three());
    let question = asks_as(&mut layer, Asker::Window, Asked::Dialog(Dialog::leave())).1;
    assert!(matches!(question[..], [Step::OpenDialog { .. }]));
    assert_eq!(chooses(&mut layer, number, 0), []);
    assert_eq!(answers(&mut layer, Request::CloseMenu), []);
    assert!(layer.is_open());
}

#[test]
fn the_app_is_suspended_while_a_menu_is_open() {
    let mut layer = layer();
    opens(&mut layer, three());
    for is_on in [false, true] {
        assert_eq!(layer.step(Event::Power(is_on)), [Step::Power(is_on)]);
    }
}
