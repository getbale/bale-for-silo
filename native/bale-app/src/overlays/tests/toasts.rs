use ui::toast::{Anchor, Content, Kind};

use super::*;
use crate::host::ToastKind;
use crate::overlays::toasts::{Bar, Room};

fn toast(title: &str, detail: Option<&str>, kind: ToastKind) -> Toast {
    Toast {
        title: title.into(),
        detail: detail.map(Into::into),
        kind,
    }
}

fn asked(number: u64, toast: Toast) -> Event {
    Event::Asked {
        number,
        asker: Asker::Page(1),
        asked: Asked::Toast(toast),
    }
}

/// Asks for it, and gives what the layer draws once it knows the room.
fn draws(layer: &mut Overlays, toast: Toast, room: Option<Room>) -> (u64, Content) {
    let number = layer.number();
    let steps = layer.step(asked(number, toast));
    assert_eq!(steps, [Step::FindRoom { toast: number }]);
    let toast = number;
    let mut steps = layer.step(Event::Room { toast, room });
    let Some(Step::DrawToast {
        toast: drawn,
        content,
        scale: 2.0,
    }) = steps.pop()
    else {
        panic!("{steps:?}");
    };
    assert_eq!((drawn, steps), (number, vec![]));
    (number, *content)
}

fn shows(layer: &mut Overlays, title: &str) -> u64 {
    let (toast, _) = draws(layer, self::toast(title, None, ToastKind::Info), None);
    let is_drawn = true;
    layer.step(Event::ToastDrawn { toast, is_drawn });
    toast
}

#[test]
fn a_toast_shows_beside_the_bar_is_read_out_once_and_goes_by_itself() {
    let mut layer = layer();
    let room = Room {
        bar: Bar::Shell,
        control: [881.0, 27.0, 28.0, 28.0],
        limit: 590.5,
    };
    let sent = toast("Request sent", Some("Soon"), ToastKind::Done);
    let (toast, content) = draws(&mut layer, sent.clone(), Some(room));
    let expected = Content {
        window: (960.0, 540.0),
        title: "Request sent".into(),
        detail: Some("Soon".into()),
        kind: Kind::Done,
        mark: ACCENT,
        anchor: Anchor::Bar {
            control: room.control,
            limit: room.limit,
        },
    };
    assert_eq!(content, expected);

    let is_drawn = true;
    let steps = layer.step(Event::ToastDrawn { toast, is_drawn });
    let wait = Step::Wait {
        timer: Timer::Toast,
        ticket: toast,
        // 4 s between two fades of 150 ms.
        after: Duration::from_millis(4300),
    };
    assert_eq!(steps, [announces("Request sent. Soon".into()), wait]);
    assert_eq!(layer.toast(), Some((&sent, "bar")));
    assert!(layer.is_showing(toast) && layer.has_toast());

    let over = Event::TimeUp {
        timer: Timer::Toast,
        ticket: toast,
    };
    let gone = [announces(String::new()), Step::ClearToast];
    assert_eq!(layer.step(over), gone);
    assert!(!layer.is_showing(toast) && layer.toast().is_none());
    assert!(!layer.has_toast());
}

#[test]
fn it_lies_beside_back_or_in_the_corner_without_a_bar() {
    let mut layer = layer();
    let info = || toast("Playback ended", None, ToastKind::Info);
    let back = Room {
        bar: Bar::Back,
        control: [820.0, 27.0, 90.0, 28.0],
        limit: 100.0,
    };
    let (_, content) = draws(&mut layer, info(), Some(back));
    assert_eq!(layer.toast().unwrap().1, "back");
    assert!(matches!(content.anchor, Anchor::Bar { limit: 100.0, .. }));
    assert_eq!((content.kind, content.detail), (Kind::Info, None));

    let (_, content) = draws(&mut layer, info(), None);
    assert_eq!(layer.toast().unwrap().1, "corner");
    assert_eq!(content.anchor, Anchor::Corner);
}

#[test]
fn a_new_one_takes_the_place_of_the_one_that_shows() {
    let mut layer = layer();
    let first = shows(&mut layer, "One");
    let second = shows(&mut layer, "Two");
    assert!(!layer.is_showing(first) && layer.is_showing(second));
    // Neither the first one's time nor its caller ends the second.
    let over = Event::TimeUp {
        timer: Timer::Toast,
        ticket: first,
    };
    assert_eq!(layer.step(over), []);
    assert_eq!(layer.step(Event::HideToast { toast: first }), []);
    assert_eq!(layer.toast().unwrap().0.title, "Two");
}

#[test]
fn its_caller_takes_it_away_by_its_number() {
    let mut layer = layer();
    let toast = shows(&mut layer, "One");
    let gone = [announces(String::new()), Step::ClearToast];
    assert_eq!(layer.step(Event::HideToast { toast }), gone);
    assert_eq!(layer.step(Event::HideToast { toast }), []);
}

#[test]
fn one_without_a_title_says_nothing_and_the_other_stays() {
    let mut layer = layer();
    let first = shows(&mut layer, "One");
    let number = layer.number();
    let toast = toast("", Some("Soon"), ToastKind::Info);
    assert_eq!(layer.step(asked(number, toast)), []);
    assert!(layer.is_showing(first) && !layer.is_showing(number));
}

#[test]
fn an_empty_detail_is_none() {
    let mut layer = layer();
    let ended = toast("Playback ended", Some(""), ToastKind::Info);
    let (toast, content) = draws(&mut layer, ended, None);
    assert_eq!(content.detail, None);
    let is_drawn = true;
    let steps = layer.step(Event::ToastDrawn { toast, is_drawn });
    assert_eq!(steps[0], announces("Playback ended".into()));
}

#[test]
fn one_that_cannot_be_drawn_is_not_read_out() {
    let mut layer = layer();
    let (toast, _) = draws(&mut layer, toast("One", None, ToastKind::Info), None);
    let is_drawn = false;
    let steps = layer.step(Event::ToastDrawn { toast, is_drawn });
    let gone = [announces(String::new()), Step::ClearToast];
    assert_eq!(steps, gone);
    assert!(!layer.is_showing(toast));
}

/// Not urgent: a screen reader ends what it is saying first.
fn announces(text: String) -> Step {
    let is_urgent = false;
    Step::Announce { text, is_urgent }
}
