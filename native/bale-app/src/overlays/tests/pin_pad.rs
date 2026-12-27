use ui::dialog::{Content, Pin};
use ui::input::Action;

use super::*;
use crate::host::Viewer;
use crate::text_fields::Text;

const PICTURE: &str = "https://cinema.example/avatars/kid.png";
const PROMPT: &str = "Enter your PIN";

fn pad() -> Request {
    Request::AskPin {
        title: PROMPT,
        profile: Viewer {
            id: "kid".into(),
            name: "Kid".into(),
            picture: Some(PICTURE.into()),
        },
    }
}

/// Opens it for [`PAGE`], with the focus in it.
fn opens(layer: &mut Overlays) -> (u64, Pin) {
    let (number, mut steps) = asks(layer, PAGE, pad());
    let url = PICTURE.into();
    assert_eq!(steps.pop(), Some(Step::Picture { number, url }));
    let [Step::OpenDialog { content, .. }] = &steps[..] else {
        panic!("{steps:?}");
    };
    let pin = content.pin.clone().unwrap();
    is_drawn(layer, number, "PIN entry");
    (number, pin)
}

fn drawn(content: &Content) -> (usize, &str, bool) {
    let pin = content.pin.as_ref().unwrap();
    (pin.digits, pin.status.as_str(), pin.error)
}

/// The dots, the line above them and whether that is what went wrong.
fn draws(steps: &[Step], expected: (usize, &str, bool)) {
    let [Step::DrawDialog(content)] = steps else {
        panic!("{steps:?}");
    };
    assert_eq!(drawn(content), expected);
}

fn types(layer: &mut Overlays, digits: &str) -> Vec<Step> {
    let mut last = Vec::new();
    for digit in digits.chars() {
        let (is_taken, steps) = down(layer, digit as i32);
        assert!(is_taken);
        assert_eq!(up(layer, digit as i32), (true, vec![]));
        last = steps;
    }
    last
}

fn told(digits: &str) -> Step {
    let digits = Text(digits.into());
    tells(Told::Pin { digits })
}

fn answers(layer: &mut Overlays, request: Request) -> Vec<Step> {
    asks(layer, PAGE, request).1
}

fn refuses(layer: &mut Overlays) -> Vec<Step> {
    let text = "Wrong PIN. Try again.".into();
    answers(layer, Request::RefusePin { text })
}

#[test]
fn the_pad_shows_whose_pin_it_asks_for() {
    let (_, pin) = opens(&mut layer());
    assert_eq!((pin.name.as_str(), pin.status.as_str()), ("Kid", PROMPT));
    assert_eq!((pin.digits, pin.error), (0, false));
    assert_eq!(pin.avatar.initial, "K");
    let fill = format!("ProfileAvatar-{:08X}.png", pin.avatar.tint);
    assert_eq!((pin.avatar.fill, pin.avatar.path), (fill, String::new()));
}

/// ProfilesLayout's sizes, which the .NET pad had.
#[test]
fn the_pad_has_the_sizes_of_the_profiles_pages() {
    let (_, pin) = opens(&mut layer());
    let sizes = (pin.width, pin.picture, pin.key_gap, pin.radius, pin.unit);
    assert_eq!(sizes, (240.0, 56.0, 12.0, 16.0, 2.0));
    assert_eq!(pin.dot, (12.0, 14.0, 1.5));
    assert_eq!(pin.key_fill, 0x1AFF_FFFF);
}

#[test]
fn four_digits_are_all_and_the_page_hears_them_once() {
    let mut layer = layer();
    opens(&mut layer);
    draws(&types(&mut layer, "123"), (3, PROMPT, false));
    let mut steps = types(&mut layer, "4");
    assert_eq!(steps.pop(), Some(told("1234")));
    draws(&steps, (4, "Checking…", false));
    // It takes no more while the page checks.
    assert_eq!(types(&mut layer, "5"), []);
    assert_eq!(down(&mut layer, BACKSPACE), (true, vec![]));
    draws(
        &answers(&mut layer, Request::CheckingPin),
        (4, "Checking…", false),
    );
}

#[test]
fn a_keyboards_number_pad_and_the_pads_own_keys_type_too() {
    let mut layer = layer();
    let (number, _) = opens(&mut layer);
    let on_number_pad = 96 + 7;
    draws(&down(&mut layer, on_number_pad).1, (1, PROMPT, false));
    for (digit, dots) in [(0, 2), (9, 3)] {
        let chosen = Event::Chosen {
            number,
            index: digit,
        };
        draws(&layer.step(chosen), (dots, PROMPT, false));
    }
    let chosen = Event::Chosen { number, index: 5 };
    assert_eq!(layer.step(chosen).pop(), Some(told("7095")));
}

#[test]
fn backspace_takes_a_digit_back_and_never_leaves() {
    let mut layer = layer();
    let (number, _) = opens(&mut layer);
    types(&mut layer, "123");
    draws(&down(&mut layer, BACKSPACE).1, (2, PROMPT, false));
    assert_eq!(up(&mut layer, BACKSPACE), (true, vec![]));
    draws(&repeats(&mut layer, BACKSPACE).1, (1, PROMPT, false));
    let on_the_pad = ui::dialog::BACKSPACE;
    let chosen = |index| Event::Chosen { number, index };
    draws(&layer.step(chosen(on_the_pad)), (0, PROMPT, false));
    draws(&layer.step(chosen(on_the_pad)), (0, PROMPT, false));
    assert_eq!(
        layer.step(chosen(on_the_pad + 1)),
        [],
        "there is no such key"
    );
    assert!(layer.is_open());
}

#[test]
fn a_wrong_pin_is_gone_and_the_next_digit_clears_what_was_wrong() {
    let mut layer = layer();
    opens(&mut layer);
    types(&mut layer, "1234");
    draws(&refuses(&mut layer), (0, "Wrong PIN. Try again.", true));
    draws(&types(&mut layer, "9"), (1, PROMPT, false));
    assert_eq!(types(&mut layer, "876").pop(), Some(told("9876")));
}

#[test]
fn back_leaves_the_pad_also_while_the_pin_is_checked() {
    for key in [ESCAPE, B] {
        for digits in ["", "12", "1234"] {
            let mut layer = layer();
            opens(&mut layer);
            types(&mut layer, digits);
            assert_eq!(repeats(&mut layer, key), (true, vec![]), "it is held");
            let closes = closes_with([tells(Told::PinLeft)]);
            assert_eq!(down(&mut layer, key), (true, closes));
            assert_eq!(refuses(&mut layer), [], "it is closed");
        }
    }
    let mut layer = layer();
    opens(&mut layer);
    let closes = closes_with([tells(Told::PinLeft)]);
    assert_eq!(layer.back(), (true, closes));
}

#[test]
fn the_page_closes_the_pad_without_an_answer() {
    let mut layer = layer();
    opens(&mut layer);
    types(&mut layer, "1234");
    assert_eq!(answers(&mut layer, Request::ClosePin), closes_with([]));
    assert_eq!(answers(&mut layer, Request::ClosePin), []);
}

#[test]
fn the_pad_goes_with_its_page() {
    let mut layer = layer();
    opens(&mut layer);
    let gone = [Step::Erase, Step::Closed];
    assert_eq!(layer.step(Event::PageLeft(PAGE)), gone);
}

#[test]
fn another_pad_starts_empty() {
    let mut layer = layer();
    let (first, _) = opens(&mut layer);
    types(&mut layer, "123");
    let (_, pin) = opens(&mut layer);
    assert_eq!(pin.digits, 0);
    let chosen = Event::Chosen {
        number: first,
        index: 1,
    };
    assert_eq!(layer.step(chosen), []);
}

#[test]
fn the_profiles_picture_comes_later() {
    let mut layer = layer();
    let (number, _) = opens(&mut layer);
    let path = "kid.png".to_owned();
    let steps = layer.step(Event::Picture { number, path });
    let [Step::DrawDialog(content)] = &steps[..] else {
        panic!("{steps:?}");
    };
    assert_eq!(content.pin.as_ref().unwrap().avatar.path, "kid.png");
}

#[test]
fn directions_and_select_are_the_keypads() {
    let mut layer = layer();
    let (number, _) = opens(&mut layer);
    for (key, action) in [
        (UP, Action::Up),
        (DOWN, Action::Down),
        (LEFT, Action::Left),
        (RIGHT, Action::Right),
        (ENTER, Action::Select),
    ] {
        assert_eq!(down(&mut layer, key), (true, vec![Step::Press(action)]));
    }
    let name = "Backspace".to_owned();
    let index = ui::dialog::BACKSPACE;
    let focused = Event::Focused {
        number,
        index,
        name: name.clone(),
    };
    assert_eq!(layer.step(focused), [Step::Focused { index, name }]);
}

#[test]
fn a_pad_that_cannot_be_drawn_is_left() {
    let mut layer = layer();
    let (number, _) = asks(&mut layer, PAGE, pad());
    let is_drawn = false;
    let steps = layer.step(Event::Drawn { number, is_drawn });
    let as_label = "Close".into();
    assert_eq!(steps.last(), Some(&Step::AnswerSoon { number, as_label }));
    let left = closes_with([tells(Told::PinLeft)]);
    assert_eq!(layer.step(Event::AnswerNow { number }), left);
}

/// What the log and the debug server can print of it.
#[test]
fn the_digits_show_nowhere() {
    let mut layer = layer();
    opens(&mut layer);
    let steps = types(&mut layer, "7319");
    assert!(!format!("{steps:?}").contains("7319"));
}
