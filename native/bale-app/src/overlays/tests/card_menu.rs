//! A card's menu, and the line that says what became of it.

use std::time::Duration;

use bale_core::catalog::card::Card;
use ui::panel::Content;

use super::*;
use crate::card_menu::{CardAction, Entry, flag_entries, flags_of};
use crate::host::Menu;

const MENU: i32 = 207;
const APPLICATION: i32 = 93;
const NAME: &str = "Card actions";
/// Of the card with focus.
const ART: [f32; 4] = [200.0, 120.0, 90.0, 135.0];

fn entries() -> Vec<Entry> {
    flag_entries(&flags_of(&Card::default())).into()
}

fn card_menu() -> Request {
    let entries = entries();
    Request::CardMenu { entries }
}

fn found(layer: &mut Overlays, number: u64, art: Option<[f32; 4]>) -> Vec<Step> {
    layer.step(Event::Card { number, art })
}

/// Asks for the menu, and says where its card is.
fn asks_for_menu(layer: &mut Overlays, art: Option<[f32; 4]>) -> (u64, Vec<Step>) {
    let (number, steps) = asks(layer, PAGE, card_menu());
    assert_eq!(steps, [Step::FindCard { number }]);
    (number, found(layer, number, art))
}

fn content(steps: &[Step]) -> Content {
    let Some(Step::OpenMenu { content, .. }) = steps.last() else {
        panic!("{steps:?}");
    };
    (**content).clone()
}

fn opens(layer: &mut Overlays) -> u64 {
    let (number, steps) = asks_for_menu(layer, Some(ART));
    content(&steps);
    is_drawn(layer, number, NAME);
    number
}

fn comes(layer: &mut Overlays) {
    let (number, steps) = asks(layer, PAGE, Request::CardMenuComes);
    assert_eq!(steps, [Step::FindCard { number }]);
    assert_eq!(found(layer, number, Some(ART)), []);
}

fn left() -> Vec<Step> {
    closes_with([tells(Told::CardMenuLeft)])
}

#[test]
fn it_opens_beside_the_cards_art_with_the_first_row_in_focus() {
    let mut layer = layer();
    let (_, steps) = asks_for_menu(&mut layer, Some(ART));
    let menu = content(&steps);
    let labels: Vec<&str> = menu.rows.iter().map(|row| row.label.as_str()).collect();
    let expected = ["Mark as Watched", "Add to Favorites", "Add to Watchlist"];
    assert_eq!(labels, expected);
    assert_eq!((menu.focus, menu.show_header, menu.scrim), (0, false, 0.4));
    let [left, top, ..] = menu.panel;
    assert_eq!(left, ART[0] + ART[2] + menu.gap_m);
    assert_eq!(top, ART[1]);
}

/// Without room on its right.
#[test]
fn a_card_at_the_right_edge_has_its_menu_on_its_left() {
    let mut layer = layer();
    let (_, steps) = asks_for_menu(&mut layer, Some([800.0, 120.0, 90.0, 135.0]));
    let menu = content(&steps);
    let [left, _, width, _] = menu.panel;
    assert_eq!(left + width, 800.0 - menu.gap_m);
}

#[test]
fn a_card_that_has_no_place_has_its_menu_at_the_left_of_the_page() {
    let mut layer = layer();
    let (_, steps) = asks_for_menu(&mut layer, None);
    let tokens = &*super::super::layout::TOKENS;
    let [left, top, ..] = content(&steps).panel;
    assert_eq!(left, tokens.content_left as f32);
    assert_eq!(top, tokens.safe_top as f32);
}

#[test]
fn a_chosen_row_closes_it_before_the_page_hears_of_it() {
    let mut layer = layer();
    let number = opens(&mut layer);
    let action = CardAction::Favorite;
    let steps = layer.step(Event::Chosen { number, index: 1 });
    assert_eq!(steps, closes_with([tells(Told::CardChosen { action })]));
    assert!(!layer.is_open());
    // What comes later of the same press is nobody's.
    assert_eq!(layer.step(Event::Chosen { number, index: 1 }), []);
    assert_eq!(up(&mut layer, ENTER), (false, vec![]));
}

/// As the key goes down, unlike a page's own menu; what goes up afterwards finds nothing open.
#[test]
fn back_and_the_menu_button_close_it_as_they_go_down() {
    for key in [ESCAPE, BACKSPACE, B, MENU, APPLICATION] {
        let mut layer = layer();
        opens(&mut layer);
        assert_eq!(down(&mut layer, key), (true, left()), "{key}");
        assert_eq!(up(&mut layer, key), (false, vec![]), "{key}");
    }
}

#[test]
fn a_key_that_was_held_when_it_opened_does_nothing_in_it() {
    let mut layer = layer();
    opens(&mut layer);
    for key in [ENTER, B, MENU] {
        assert_eq!(repeats(&mut layer, key), (true, vec![]), "{key}");
        assert!(up(&mut layer, key).1.is_empty(), "{key}");
    }
    assert!(layer.is_open());
}

#[test]
fn left_is_the_drawings_and_leaves_it_open() {
    let mut layer = layer();
    opens(&mut layer);
    let press = Step::Press(ui::input::Action::Left);
    assert_eq!(down(&mut layer, LEFT), (true, vec![press]));
    assert!(layer.is_open());
}

#[test]
fn back_without_a_key_closes_it() {
    let mut layer = layer();
    opens(&mut layer);
    assert_eq!(layer.back(), (true, left()));
    assert_eq!(layer.back(), (false, vec![]));
}

#[test]
fn a_menu_that_can_not_be_drawn_is_left_and_the_viewer_hears_so() {
    let mut layer = layer();
    let (number, _) = asks_for_menu(&mut layer, Some(ART));
    let is_drawn = false;
    let steps = layer.step(Event::Drawn { number, is_drawn });
    assert_eq!(steps.last(), Some(&tells(Told::CardMenuLeft)));
    assert!(!layer.is_open());
    let toast = layer.toast().map(|(toast, _)| toast.title.clone());
    assert_eq!(toast.as_deref(), Some("This couldn't open"));
}

#[test]
fn the_page_takes_its_menu_with_it() {
    let mut layer = layer();
    opens(&mut layer);
    assert_eq!(layer.step(Event::PageLeft(OTHER_PAGE)), []);
    let steps = layer.step(Event::PageLeft(PAGE));
    assert_eq!(steps, [Step::Erase, Step::Closed]);
}

#[test]
fn it_stays_beside_where_its_card_was_in_a_window_of_another_size() {
    let mut layer = layer();
    opens(&mut layer);
    let window = Window {
        width: 1280.0,
        height: 720.0,
        scale: 1.5,
    };
    let steps = layer.step(Event::Window(window));
    assert_eq!(steps, [Step::Resize(window)]);
}

#[test]
fn another_menu_takes_its_place() {
    let mut layer = layer();
    let first = opens(&mut layer);
    asks(&mut layer, PAGE, Request::ShowMenu(Menu::default()));
    assert!(!layer.is_card_menu_open());
    assert_eq!(
        layer.step(Event::Chosen {
            number: first,
            index: 0
        }),
        []
    );
}

// ---- One whose flags are read first

/// The focus may be on another card by the time that the answer is there.
#[test]
fn a_menu_that_comes_opens_beside_the_card_that_had_focus_then() {
    let mut layer = layer();
    comes(&mut layer);
    assert!(!layer.is_open());
    let (number, steps) = asks(&mut layer, PAGE, card_menu());
    assert_eq!(content(&steps).panel[1], ART[1]);
    is_drawn(&mut layer, number, NAME);
    assert!(layer.is_open());
}

#[test]
fn back_leaves_a_menu_that_comes_and_the_page_keeps_every_other_key() {
    for key in [ESCAPE, BACKSPACE, B] {
        let mut layer = layer();
        let press = |is_down, is_repeat| Press {
            key,
            is_down,
            is_repeat,
        };
        assert_eq!(layer.key_of_page(press(true, false)), (false, vec![]));
        comes(&mut layer);
        let other = Press {
            key: DOWN,
            ..press(true, false)
        };
        assert_eq!(layer.key_of_page(other), (false, vec![]));
        assert_eq!(layer.key_of_page(press(false, false)), (false, vec![]));
        assert_eq!(layer.key_of_page(press(true, true)), (true, vec![]));
        let left = (true, vec![tells(Told::CardMenuLeft)]);
        assert_eq!(layer.key_of_page(press(true, false)), left);
        assert_eq!(layer.key_of_page(press(true, false)), (false, vec![]));
    }
}

#[test]
fn back_without_a_key_leaves_a_menu_that_comes() {
    let mut layer = layer();
    comes(&mut layer);
    assert_eq!(layer.back(), (true, vec![tells(Told::CardMenuLeft)]));
    assert_eq!(layer.back(), (false, vec![]));
}

#[test]
fn a_menu_that_does_not_come_after_all_leaves_back_to_the_page() {
    let mut layer = layer();
    comes(&mut layer);
    assert_eq!(asks(&mut layer, PAGE, Request::CloseMenu).1, []);
    assert_eq!(layer.back(), (false, vec![]));

    comes(&mut layer);
    assert_eq!(layer.step(Event::PageLeft(PAGE)), []);
    assert_eq!(layer.back(), (false, vec![]));
}

// ---- What became of it

const REFUSED: &str = "Couldn't update. Try again.";

fn says(layer: &mut Overlays) -> (u64, Vec<Step>) {
    let text = REFUSED.into();
    asks(layer, PAGE, Request::MenuStatus { text })
}

fn draws_status(window: Window) -> Step {
    let text = REFUSED.into();
    Step::DrawStatus { text, window }
}

fn gone() -> [Step; 2] {
    let (text, is_urgent) = (String::new(), false);
    [Step::Announce { text, is_urgent }, Step::ClearStatus]
}

#[test]
fn what_became_of_it_shows_for_five_seconds_and_is_read_out_at_once() {
    let mut layer = layer();
    let (first, steps) = says(&mut layer);
    let wait = |ticket| Step::Wait {
        timer: Timer::Status,
        ticket,
        after: Duration::from_secs(5),
    };
    let announce = Step::Announce {
        text: REFUSED.into(),
        is_urgent: true,
    };
    assert_eq!(steps, [draws_status(WINDOW), announce, wait(first)]);
    assert!(!layer.is_open());
    assert_eq!(layer.status(), Some(REFUSED));

    // Another one starts the time again.
    let (second, steps) = says(&mut layer);
    assert_eq!(steps.last(), Some(&wait(second)));
    let timer = Timer::Status;
    let over = |ticket| Event::TimeUp { timer, ticket };
    assert_eq!(layer.step(over(first)), []);
    assert_eq!(layer.step(over(second)), gone());
    assert_eq!(layer.status(), None);
}

#[test]
fn the_line_goes_when_a_menu_opens_and_not_while_one_comes() {
    let mut layer = layer();
    says(&mut layer);
    comes(&mut layer);
    assert_eq!(layer.status(), Some(REFUSED));
    let (_, steps) = asks(&mut layer, PAGE, card_menu());
    assert_eq!(steps[..2], gone());
    assert_eq!(steps.len(), 3);
}

#[test]
fn the_line_goes_with_its_page_only() {
    let mut layer = layer();
    says(&mut layer);
    assert_eq!(layer.step(Event::PageLeft(OTHER_PAGE)), []);
    assert_eq!(layer.step(Event::PageLeft(PAGE)), gone());
    assert_eq!(layer.status(), None);
}

#[test]
fn the_line_is_drawn_again_in_a_window_of_another_size() {
    let mut layer = layer();
    says(&mut layer);
    let window = Window {
        width: 1280.0,
        ..WINDOW
    };
    assert_eq!(layer.step(Event::Window(window)), [draws_status(window)]);
}

/// A page that the viewer has left may still say something: not this.
#[test]
fn what_is_about_a_card_needs_the_page_on_screen() {
    let status = Request::MenuStatus {
        text: REFUSED.into(),
    };
    for request in [card_menu(), Request::CardMenuComes, status] {
        assert!(Asked::of(request).unwrap().is_about_a_card());
    }
    let menu = Request::ShowMenu(Menu::default());
    assert!(!Asked::of(menu).unwrap().is_about_a_card());
}
