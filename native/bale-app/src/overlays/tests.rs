//! The layer as its runtime sees it.

mod asks;
mod card_menu;
mod dialogs;
mod menus;
mod pin_pad;
mod toasts;

use ui::input::Press;

use super::dialogs::Dialog;
use super::*;
use crate::host::Request;

/// The page that asks, and another one.
const PAGE: u64 = 7;
const OTHER_PAGE: u64 = 8;

const LEFT: i32 = 37;
const UP: i32 = 38;
const RIGHT: i32 = 39;
const DOWN: i32 = 40;
const ENTER: i32 = 13;
const ESCAPE: i32 = 27;
const BACKSPACE: i32 = 8;
const TAB: i32 = 9;
const B: i32 = 196;

const WINDOW: Window = Window {
    width: 960.0,
    height: 540.0,
    scale: 2.0,
};
const ACCENT: u32 = 0xFF4C_AF50;

/// A layer in its window.
fn layer() -> Overlays {
    let mut layer = Overlays::default();
    assert_eq!(layer.step(Event::Window(WINDOW)), []);
    assert_eq!(layer.step(Event::Accent(ACCENT)), []);
    layer
}

/// Asks for it as this page does.
fn asks(layer: &mut Overlays, app: u64, request: Request) -> (u64, Vec<Step>) {
    let asked = Asked::of(request).unwrap();
    asks_as(layer, Asker::Page(app), asked)
}

fn asks_as(layer: &mut Overlays, asker: Asker, asked: Asked) -> (u64, Vec<Step>) {
    let number = layer.number();
    let steps = layer.step(Event::Asked {
        number,
        asker,
        asked,
    });
    (number, steps)
}

/// Its drawing is there, and the layer has the host's focus.
fn is_drawn(layer: &mut Overlays, number: u64, name: &str) {
    let steps = layer.step(Event::Drawn {
        number,
        is_drawn: true,
    });
    let name: String = name.into();
    assert!(matches!(&steps[..], [Step::SetActive(_), Step::TakeFocus { name: n }] if *n == name));
    let has_focus = layer.step(Event::HasFocus(true));
    assert_eq!(has_focus, [Step::SetActive(true)]);
}

fn down(layer: &mut Overlays, key: i32) -> (bool, Vec<Step>) {
    press(layer, key, true, false)
}

fn up(layer: &mut Overlays, key: i32) -> (bool, Vec<Step>) {
    press(layer, key, false, false)
}

/// It is held.
fn repeats(layer: &mut Overlays, key: i32) -> (bool, Vec<Step>) {
    press(layer, key, true, true)
}

fn press(layer: &mut Overlays, key: i32, is_down: bool, is_repeat: bool) -> (bool, Vec<Step>) {
    layer.key(Press {
        key,
        is_down,
        is_repeat,
    })
}

/// What closes it: the focus is back before the drawing is gone, and the answer comes last.
fn closes_with(answer: impl IntoIterator<Item = Step>) -> Vec<Step> {
    let mut steps = vec![Step::GiveFocusBack, Step::Erase, Step::Closed];
    steps.extend(answer);
    steps
}

fn tells(told: Told) -> Step {
    Step::Tell { app: PAGE, told }
}
