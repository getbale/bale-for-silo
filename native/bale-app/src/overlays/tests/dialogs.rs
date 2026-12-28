use bale_core::saved_servers::SavedServerState;
use ui::dialog::{Content, Reader};
use ui::input::Action;

use super::*;
use crate::host::Button;
use crate::overlays::layout::TOKENS;
use crate::test_visit::saved::household;

fn question(first: Button, alternative: Option<&'static str>, scrolls: bool) -> Request {
    Request::Question {
        title: "Remove the server?".into(),
        text: "Its accounts go too.".into(),
        scrolls,
        confirm: "Remove",
        alternative,
        other: "Cancel",
        first,
    }
}

fn plain_question() -> Request {
    question(Button::Other, None, false)
}

fn offer() -> Request {
    Request::Offer {
        title: "Open this profile next time?".into(),
        text: "You can change it in Settings.",
        accept: "Always open",
        decline: "Not now",
    }
}

fn consent() -> Request {
    Request::Consent {
        title: "Connect without encryption?",
        text: "Others on the network can read along.".into(),
        accept: "Connect",
        decline: "Cancel",
    }
}

fn reader(text: &str) -> Request {
    Request::Reader {
        title: "The title".into(),
        facts: Some("2024".into()),
        tagline: Some(" ".into()),
        text: text.into(),
    }
}

fn link() -> Request {
    Request::LinkCode {
        title: "Privacy Policy",
        text: "Scan this code.",
        address: "https://example.org/privacy",
        code: "Scan to read it",
    }
}

/// The drawing that opens.
fn opened(steps: Vec<Step>) -> Content {
    let [
        Step::OpenDialog {
            content,
            window: WINDOW,
            ..
        },
    ] = &steps[..]
    else {
        panic!("{steps:?}");
    };
    (**content).clone()
}

/// Opens it for [`PAGE`], with the focus in it.
fn opens(layer: &mut Overlays, request: Request) -> (u64, Content) {
    let (number, steps) = asks(layer, PAGE, request);
    let content = opened(steps);
    is_drawn(layer, number, &content.title);
    (number, content)
}

fn labels(content: &Content) -> Vec<(&str, bool)> {
    let button = |button: &ui::dialog::Button| {
        assert!(button.enabled);
        button.destructive
    };
    let buttons = content.buttons.iter();
    buttons.map(|b| (b.label.as_str(), button(b))).collect()
}

fn chooses(layer: &mut Overlays, number: u64, index: usize) -> Vec<Step> {
    layer.step(Event::Chosen { number, index })
}

/// A press of Back, which the layer has to itself.
fn back(layer: &mut Overlays, key: i32) -> Vec<Step> {
    assert_eq!(down(layer, key), (true, vec![]));
    let (is_taken, steps) = up(layer, key);
    assert!(is_taken);
    steps
}

fn opens_leave(layer: &mut Overlays) -> (u64, Content) {
    let (number, steps) = asks_as(layer, Asker::Window, Asked::Dialog(Dialog::leave()));
    let content = opened(steps);
    is_drawn(layer, number, "Leave Bale?");
    (number, content)
}

// ---- What each one looks like

#[test]
fn a_question_starts_on_its_safe_button_and_another_order_has_that_one_last() {
    for (first, alternative, order, focus) in [
        (Button::Other, None, vec!["Cancel", "Remove"], 0),
        (Button::Confirm, None, vec!["Remove", "Cancel"], 0),
        (
            Button::Alternative,
            Some("Sign out"),
            vec!["Sign out", "Remove", "Cancel"],
            0,
        ),
        (
            Button::Confirm,
            Some("Sign out"),
            vec!["Sign out", "Remove", "Cancel"],
            1,
        ),
        (
            Button::Other,
            Some("Sign out"),
            vec!["Cancel", "Sign out", "Remove"],
            0,
        ),
    ] {
        let mut layer = layer();
        let (_, content) = opens(&mut layer, question(first, alternative, false));
        let expected: Vec<_> = order
            .iter()
            .map(|label| (*label, *label == "Remove"))
            .collect();
        assert_eq!(labels(&content), expected);
        assert_eq!(content.focus, focus);
        assert_eq!(content.message.as_deref(), Some("Its accounts go too."));
        assert!(!content.scroll);
    }
}

#[test]
fn the_buttons_share_the_card_by_their_number() {
    let tokens = &*TOKENS;
    for (request, count) in [
        (plain_question(), 2),
        (question(Button::Other, Some("Sign out"), false), 3),
        (reader("Text"), 1),
    ] {
        let mut layer = layer();
        let (_, content) = opens(&mut layer, request);
        let places = content.places;
        assert_eq!(content.buttons.len(), count);
        assert_eq!(places.width, tokens.dialog_width as f32);
        assert_eq!(places.inner, tokens.dialog_inner_width as f32);
        assert_eq!(places.button_radius, tokens.button_radius as f32);
        let taken =
            places.button_width * count as f32 + tokens.gap_medium as f32 * (count - 1) as f32;
        let is_full = places.inner - taken < count as f32;
        // One button alone has half the width.
        let is_half = count == 1 && places.button_width * 2.0 == places.inner;
        assert!(is_full || is_half, "{count}: {places:?}");
        assert!(taken <= places.inner);
    }
}

#[test]
fn an_offer_has_its_yes_in_focus_and_consent_its_no() {
    let mut layer = layer();
    let (_, content) = opens(&mut layer, offer());
    assert_eq!(
        labels(&content),
        [("Not now", false), ("Always open", false)]
    );
    assert_eq!(content.focus, 1);
    let (_, content) = opens(&mut layer, consent());
    assert_eq!(labels(&content), [("Connect", false), ("Cancel", false)]);
    assert_eq!(content.focus, 1);
}

#[test]
fn the_reader_leaves_out_what_is_blank() {
    let mut layer = layer();
    let (_, content) = opens(&mut layer, reader("First.\n\nSecond."));
    let text = Reader {
        facts: Some("2024".into()),
        tagline: None,
        synopsis: Some("First.\n\nSecond.".into()),
    };
    assert_eq!(content.reader, Some(text));
    assert_eq!((content.message.as_deref(), content.scroll), (None, false));
    assert_eq!(labels(&content), [("Close", false)]);
}

#[test]
fn a_question_without_a_text_has_no_line_for_it() {
    let mut wordless = plain_question();
    if let Request::Question { text, .. } = &mut wordless {
        " ".clone_into(text);
    }
    let (_, content) = opens(&mut layer(), wordless);
    assert_eq!(content.message, None);
    assert_eq!(labels(&content), [("Cancel", false), ("Remove", true)]);
    assert_eq!(content.focus, 0);
}

#[test]
fn signing_out_says_whose_account_and_what_goes_with_it() {
    let asks = |saved: &SavedServerState| {
        let mut layer = layer();
        let dialog = Asked::Dialog(Dialog::sign_out(saved));
        let content = opened(asks_as(&mut layer, Asker::Window, dialog).1);
        assert_eq!(labels(&content), [("Cancel", false), ("Sign out", true)]);
        assert_eq!(content.focus, 0);
        (content.title, content.message.unwrap())
    };
    let alone =
        "This account and its settings will be removed from this Xbox, along with its server.";
    let account = "This account and its settings will be removed from this Xbox.";
    let mut saved = household();
    assert_eq!(asks(&saved), ("Sign out of sam?".into(), account.into()));
    saved.active_server_id = Some("second".into());
    saved.active_account_id = Some("alex".into());
    assert_eq!(asks(&saved), ("Sign out of alex?".into(), alone.into()));
    // Nobody is signed in to the open server.
    saved.active_account_id = None;
    assert_eq!(asks(&saved), ("Sign out?".into(), account.into()));
    saved.accounts.retain(|account| account.id != "alex");
    assert_eq!(asks(&saved), ("Sign out?".into(), alone.into()));
    let nothing = SavedServerState::default();
    assert_eq!(asks(&nothing), ("Sign out?".into(), account.into()));
}

#[test]
fn leaving_bale_starts_on_stay_and_destroys_nothing() {
    let (_, content) = opens_leave(&mut layer());
    assert_eq!(content.title, "Leave Bale?");
    let text = "Are you sure you want to leave the app?";
    assert_eq!(content.message.as_deref(), Some(text));
    assert_eq!(labels(&content), [("Stay", false), ("Leave", false)]);
    assert_eq!(content.focus, 0);
}

// ---- Answers

/// The page places its focus when it has the host's again, and then hears the answer, which may bring the next question.
#[test]
fn a_question_gives_focus_back_before_its_page_hears_the_answer() {
    for (index, answer) in [
        (0, Told::Dismissed),
        (1, Told::Alternative),
        (2, Told::Confirmed),
    ] {
        let mut layer = layer();
        let request = question(Button::Other, Some("Sign out"), false);
        let (number, _) = opens(&mut layer, request);
        let closes = closes_with([tells(Told::RestoreFocus), tells(answer)]);
        assert_eq!(chooses(&mut layer, number, index), closes);
        assert!(!layer.is_open());
        assert_eq!(chooses(&mut layer, number, index), [], "it is closed");
    }
}

#[test]
fn consent_answers_as_a_question_does() {
    for (index, answer) in [(0, Told::Confirmed), (1, Told::Dismissed)] {
        let mut layer = layer();
        let (number, _) = opens(&mut layer, consent());
        let closes = closes_with([tells(Told::RestoreFocus), tells(answer)]);
        assert_eq!(chooses(&mut layer, number, index), closes);
    }
}

#[test]
fn the_page_of_an_offer_places_its_focus_with_the_answer() {
    for (index, answer) in [(0, Told::Dismissed), (1, Told::Confirmed)] {
        let mut layer = layer();
        let (number, _) = opens(&mut layer, offer());
        assert_eq!(
            chooses(&mut layer, number, index),
            closes_with([tells(answer)])
        );
    }
}

#[test]
fn a_text_closes_without_a_word() {
    let mut layer = layer();
    let (number, _) = opens(&mut layer, reader("Text"));
    assert_eq!(chooses(&mut layer, number, 0), closes_with([]));
}

#[test]
fn the_host_hears_the_answer_to_its_own_questions() {
    for (index, answer) in [(0, Answer::Dismissed), (1, Answer::Confirmed)] {
        let mut layer = layer();
        let (number, _) = opens_leave(&mut layer);
        let told = Step::Answer { number, answer };
        assert_eq!(chooses(&mut layer, number, index), closes_with([told]));
    }
}

// ---- Back

#[test]
fn back_is_the_safe_answer_and_counts_when_it_is_let_go() {
    for key in [ESCAPE, BACKSPACE, B] {
        let mut layer = layer();
        opens(&mut layer, plain_question());
        let closes = closes_with([tells(Told::RestoreFocus), tells(Told::Dismissed)]);
        assert_eq!(back(&mut layer, key), closes);
    }
}

/// The Back that brought the dialog is held, and let go in it.
#[test]
fn a_back_from_before_the_dialog_does_nothing_in_it() {
    let mut layer = layer();
    opens(&mut layer, plain_question());
    assert_eq!(repeats(&mut layer, ESCAPE), (true, vec![]));
    assert_eq!(up(&mut layer, ESCAPE), (true, vec![]));
    assert!(layer.is_open());
    // Nor does one that goes down in the question before it.
    assert_eq!(down(&mut layer, ESCAPE), (true, vec![]));
    let (number, _) = opens(&mut layer, plain_question());
    assert_eq!(up(&mut layer, ESCAPE), (true, vec![]));
    assert!(layer.is_open());
    assert!(!back(&mut layer, ESCAPE).is_empty());
    assert_eq!(chooses(&mut layer, number, 0), []);
}

#[test]
fn a_back_without_a_key_dismisses_all_but_the_question_to_leave() {
    let mut layer = layer();
    assert_eq!(layer.back(), (false, vec![]));
    for (request, answers) in [
        (
            plain_question(),
            vec![tells(Told::RestoreFocus), tells(Told::Dismissed)],
        ),
        (offer(), vec![tells(Told::Dismissed)]),
        (reader("Text"), vec![]),
    ] {
        opens(&mut layer, request);
        assert_eq!(layer.back(), (true, closes_with(answers)));
    }
    opens_leave(&mut layer);
    assert_eq!(layer.back(), (true, vec![]));
    assert!(layer.is_open());
    assert!(!back(&mut layer, ESCAPE).is_empty(), "its own Back is Stay");
}

// ---- Keys

#[test]
fn directions_and_select_are_the_drawings() {
    let mut layer = layer();
    opens(&mut layer, plain_question());
    for (key, action) in [
        (LEFT, Action::Left),
        (RIGHT, Action::Right),
        (ENTER, Action::Select),
    ] {
        assert_eq!(down(&mut layer, key), (true, vec![Step::Press(action)]));
        assert_eq!(up(&mut layer, key), (true, vec![]));
    }
    // The press that opened it is held on.
    assert_eq!(repeats(&mut layer, ENTER), (true, vec![]));
    assert_eq!(down(&mut layer, TAB), (true, vec![]), "it leads nowhere");
    let letter = 65;
    assert_eq!(down(&mut layer, letter), (false, vec![]));
}

#[test]
fn up_and_down_scroll_a_text_and_do_nothing_else() {
    let scrolling = question(Button::Alternative, Some("Sign out"), true);
    for (request, scrolls) in [
        (reader("Text"), true),
        (scrolling, true),
        (plain_question(), false),
        (offer(), false),
    ] {
        let mut layer = layer();
        let (_, content) = opens(&mut layer, request);
        assert_eq!(content.scroll, scrolls && content.reader.is_none());
        for (key, action) in [(UP, Action::Up), (DOWN, Action::Down)] {
            let expected = if scrolls {
                vec![Step::Press(action)]
            } else {
                vec![]
            };
            assert_eq!(down(&mut layer, key), (true, expected.clone()));
            assert_eq!(repeats(&mut layer, key), (true, expected));
            assert_eq!(up(&mut layer, key), (true, vec![]));
        }
    }
}

#[test]
fn a_key_with_nothing_open_is_nobodys() {
    for key in [ESCAPE, ENTER, UP, TAB] {
        assert_eq!(down(&mut layer(), key), (false, vec![]));
    }
}

#[test]
fn a_screen_reader_hears_the_button_with_focus() {
    let mut layer = layer();
    let (number, _) = opens(&mut layer, plain_question());
    let focused = |index| Event::Focused {
        number,
        index,
        name: "Remove".into(),
    };
    let said = Step::Focused {
        index: 1,
        name: "Remove".into(),
    };
    assert_eq!(layer.step(focused(1)), [said]);
    assert_eq!(layer.step(focused(2)), [], "there is none");
}

// ---- One at a time

/// The page's next question can come before the last one is answered.
#[test]
fn a_question_takes_the_place_of_what_is_open() {
    let mut layer = layer();
    let (first, _) = opens(&mut layer, plain_question());
    let (second, steps) = asks(&mut layer, PAGE, offer());
    assert_eq!(opened(steps).title, "Open this profile next time?");
    // The host's focus stays where it is, on the layer.
    let is_drawn = true;
    let shown = layer.step(Event::Drawn {
        number: second,
        is_drawn,
    });
    let name = "Open this profile next time?".into();
    assert_eq!(shown, [Step::SetActive(true), Step::TakeFocus { name }]);
    assert_eq!(chooses(&mut layer, first, 1), [], "nobody hears of it");
    assert_eq!(
        chooses(&mut layer, second, 1),
        closes_with([tells(Told::Confirmed)])
    );
}

/// The host would keep it, and give the focus back to where that one came from.
#[test]
fn the_host_hears_that_its_question_lost_its_place() {
    let mut layer = layer();
    let (number, _) = opens_leave(&mut layer);
    let steps = asks(&mut layer, PAGE, offer()).1;
    let answer = Answer::Dismissed;
    assert_eq!(steps[0], Step::Answer { number, answer });
    opened(steps[1..].to_vec());
}

#[test]
fn what_is_open_already_does_not_open_again() {
    let mut read = layer();
    opens(&mut read, reader("Text"));
    assert_eq!(asks(&mut read, PAGE, reader("Text")).1, []);
    for dialog in [Dialog::leave(), Dialog::sign_out(&household())] {
        let mut layer = layer();
        let first = asks_as(&mut layer, Asker::Window, Asked::Dialog(dialog.clone()));
        opened(first.1);
        let again = asks_as(&mut layer, Asker::Window, Asked::Dialog(dialog));
        assert_eq!(again.1, []);
    }
}

/// A title's overview comes in two parts: the reader is open with the first one.
#[test]
fn the_open_reader_reads_on_with_another_text() {
    let update = |text: &str| Request::UpdateReader {
        title: "The title".into(),
        facts: None,
        tagline: None,
        text: text.into(),
    };
    let mut layer = layer();
    assert_eq!(
        asks(&mut layer, PAGE, update("Whole")).1,
        [],
        "it is closed"
    );
    let (_, mut content) = opens(&mut layer, reader("Part"));
    let (_, steps) = asks(&mut layer, PAGE, update("Whole"));
    content.reader = Some(Reader {
        synopsis: Some("Whole".into()),
        ..Reader::default()
    });
    let name = "The title".into();
    let drawn = [
        Step::DrawDialog(Box::new(content)),
        Step::TakeFocus { name },
    ];
    assert_eq!(steps, drawn);
    assert_eq!(asks(&mut layer, OTHER_PAGE, update("Other")).1, []);
}

// ---- The link

#[test]
fn a_link_is_there_with_its_code() {
    let (_, content) = opens(&mut layer(), link());
    assert_eq!(content.title, "Privacy Policy");
    assert_eq!(labels(&content), [("Done", false), ("Open in Edge", false)]);
    assert_eq!(content.focus, 0);
    let qr = content.qr.unwrap();
    let address = "https://example.org/privacy";
    assert_eq!(qr.address, address);
    assert_eq!(Some(qr.code), crate::qr_code::qr_code(address));
    assert_eq!((qr.frame, qr.radius, qr.pad), (160.0, 12.0, 8.0));
    assert_eq!((qr.address_width, qr.gap), (320.0, 10.0));
}

#[test]
fn a_link_stays_until_a_browser_has_it() {
    let mut layer = layer();
    let (number, _) = asks(&mut layer, PAGE, link());
    is_drawn(&mut layer, number, "Privacy Policy");
    let address = "https://example.org/privacy".to_owned();
    let launch = [Step::OpenLink { number, address }];
    assert_eq!(chooses(&mut layer, number, 1), launch);
    assert_eq!(chooses(&mut layer, number, 1), [], "one at a time");
    let opened = |is_opened| Event::LinkOpened { number, is_opened };
    assert_eq!(layer.step(opened(false)), []);
    assert_eq!(chooses(&mut layer, number, 1), launch);
    assert_eq!(layer.step(opened(true)), closes_with([]));
    assert_eq!(layer.step(opened(true)), [], "it was closed meanwhile");
}

// ---- Whoever asked is gone

#[test]
fn a_dialog_goes_with_its_page_without_an_answer() {
    let mut layer = layer();
    let (number, _) = opens(&mut layer, plain_question());
    assert_eq!(layer.step(Event::PageLeft(OTHER_PAGE)), []);
    let gone = [Step::Erase, Step::Closed];
    assert_eq!(layer.step(Event::PageLeft(PAGE)), gone);
    assert_eq!(chooses(&mut layer, number, 1), []);
    assert_eq!(layer.step(Event::PageLeft(PAGE)), []);
}

#[test]
fn a_question_of_the_window_goes_when_its_page_does() {
    let mut layer = layer();
    let (number, _) = opens_leave(&mut layer);
    assert_eq!(layer.step(Event::PageLeft(PAGE)), []);
    let other = Event::QuestionLeft { number: number + 1 };
    assert_eq!(layer.step(other), []);
    let gone = [Step::Erase, Step::Closed];
    assert_eq!(layer.step(Event::QuestionLeft { number }), gone);
}

// ---- Without a drawing (behavior-spec ST-6a)

#[test]
fn a_dialog_that_cannot_be_drawn_answers_as_back_would_after_the_turn() {
    let mut requests = vec![
        (
            plain_question(),
            "Cancel",
            vec![tells(Told::RestoreFocus), tells(Told::Dismissed)],
        ),
        (offer(), "Not now", vec![tells(Told::Dismissed)]),
        (reader("Text"), "Close", vec![]),
    ];
    for (request, label, answers) in requests.drain(..) {
        let mut layer = layer();
        let (number, _) = asks(&mut layer, PAGE, request);
        let is_drawn = false;
        let mut steps = layer.step(Event::Drawn { number, is_drawn });
        let as_label = label.to_owned();
        assert_eq!(steps.pop(), Some(Step::AnswerSoon { number, as_label }));
        assert!(matches!(steps[..], [Step::FindRoom { .. }]));
        assert_eq!(layer.toast().unwrap().0.title, "This couldn't open");
        assert!(layer.is_open(), "whoever asked has its turn first");
        let answered = layer.step(Event::AnswerNow { number });
        assert_eq!(answered, closes_with(answers));
    }
}

#[test]
fn the_safe_answer_leaves_what_was_asked_since_alone() {
    let mut layer = layer();
    let (number, _) = asks(&mut layer, PAGE, plain_question());
    let is_drawn = false;
    layer.step(Event::Drawn { number, is_drawn });
    opens(&mut layer, offer());
    assert_eq!(layer.step(Event::AnswerNow { number }), []);
    assert!(layer.is_open());
}

#[test]
fn nothing_that_changes_something_is_ever_the_safe_answer() {
    let dialogs = [
        (Dialog::leave(), "Stay"),
        (Dialog::sign_out(&household()), "Cancel"),
        (
            Dialog::link("Link".into(), String::new(), String::new()),
            "Done",
        ),
    ];
    for (dialog, label) in dialogs {
        assert_eq!(dialog.safe_answer(), label);
    }
}

// ---- The window and the app

#[test]
fn an_open_dialog_follows_the_window_and_the_app() {
    let mut layer = layer();
    assert_eq!(layer.step(Event::Power(false)), [], "nothing is open");
    opens(&mut layer, plain_question());
    assert_eq!(layer.step(Event::Window(WINDOW)), []);
    let larger = Window {
        width: 1280.0,
        height: 720.0,
        scale: 1.5,
    };
    assert_eq!(layer.step(Event::Window(larger)), [Step::Resize(larger)]);
    for is_on in [false, true] {
        assert_eq!(layer.step(Event::Power(is_on)), [Step::Power(is_on)]);
    }
    assert_eq!(layer.step(Event::HasFocus(false)), [Step::SetActive(false)]);
}
