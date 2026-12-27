//! The menu on a page that is nothing but one card with focus.

use bale_core::catalog::collections::CollectionTarget;
use bale_core::http_request::Failure;

use super::*;
use crate::failure_text::refused;

struct OneCard {
    menu: FlagMenu,
    card: Option<Subject>,
    /// What the card shows, and what it showed before the last change.
    shown: Flags,
    before: Flags,
    watched: Vec<String>,
    steps: Vec<Step<Draw, CardCall>>,
}

#[derive(Debug, PartialEq)]
struct Draw;

impl page::Call for CardCall {
    type Answer = CardAnswer;

    fn name(&self) -> &'static str {
        self.name()
    }

    fn make(&self, api: Api, memory: &Memory) -> Result<CardAnswer, ApiError> {
        self.make(api, memory)
    }
}

impl Page for OneCard {
    type Drawn = CardPress;
    type Draw = Draw;
    type Call = CardCall;

    fn step(&mut self, event: page::Event<CardPress, CardCall>) -> Vec<Step<Draw, CardCall>> {
        match event {
            page::Event::Close => self.menu.leave(),
            page::Event::HostFocus(false) => self.menu.lose_focus(),
            page::Event::Drawn { event, .. } => self.card_pressed(event),
            page::Event::TimeUp { timer, ticket } => assert!(self.hold_is_over(timer, ticket)),
            page::Event::Told(told) => assert!(self.told_of_menu(&told)),
            page::Event::Answered { call, answer } => self.card_answered(call, answer),
            event => panic!("{event:?}"),
        }
        std::mem::take(&mut self.steps)
    }

    fn describe(&self) -> String {
        String::new()
    }
}

impl HasFlagMenu for OneCard {
    fn flag_menu(&mut self) -> &mut FlagMenu {
        &mut self.menu
    }

    fn menu_subject(&self) -> Option<Subject> {
        self.card.clone()
    }

    fn press_card() -> Draw {
        Draw
    }

    fn card_call(call: CardCall) -> CardCall {
        call
    }

    fn card_answer(answer: CardAnswer) -> Option<CardAnswer> {
        Some(answer)
    }

    fn set_flags(&mut self, flags: Flags) {
        self.before = std::mem::replace(&mut self.shown, flags);
    }

    fn restore_flags(&mut self, restore: Restore) {
        assert_eq!(restore.content_id, self.shown.content_id);
        self.shown = self.before.clone();
    }

    fn episode_watched(&mut self, content_id: String) {
        self.watched.push(content_id);
    }

    fn push(&mut self, step: Step<Draw, CardCall>) {
        self.steps.push(step);
    }
}

type Steps = Vec<Step<Draw, CardCall>>;

fn flags(id: &str) -> Flags {
    Subject::episode(id, false).flags
}

fn page(kind: Kind) -> OneCard {
    let flags = flags("a");
    OneCard {
        menu: FlagMenu::default(),
        card: Some(Subject {
            kind,
            flags: flags.clone(),
        }),
        shown: flags.clone(),
        before: flags,
        watched: Vec::new(),
        steps: Vec::new(),
    }
}

impl OneCard {
    fn press(&mut self, press: CardPress) -> Steps {
        let (event, place) = (press, 0);
        self.step(page::Event::Drawn { event, place })
    }

    fn chooses(&mut self, action: CardAction) -> Steps {
        self.step(page::Event::Told(Told::CardChosen { action }))
    }

    /// Opens the menu, chooses this, and gives the call for it.
    fn changes(&mut self, action: CardAction) -> CardCall {
        self.press(CardPress::Menu);
        only_call(self.chooses(action))
    }

    fn answered(&mut self, call: CardCall, answer: Result<CardAnswer, ApiError>) -> Steps {
        self.step(page::Event::Answered { call, answer })
    }

    /// Menu on a card whose flags have to be read: the read.
    fn begins_to_read(&mut self) -> CardCall {
        let mut steps = self.press(CardPress::Menu);
        assert_eq!(steps.remove(0), Step::Ask(Request::CardMenuComes));
        only_call(steps)
    }
}

fn only_call(steps: Steps) -> CardCall {
    let [Step::Call(call)] = &steps[..] else {
        panic!("{steps:?}");
    };
    call.clone()
}

fn rows(steps: &Steps) -> Vec<&'static str> {
    let [Step::Ask(Request::CardMenu { entries })] = &steps[..] else {
        panic!("{steps:?}");
    };
    entries.iter().map(|entry| entry.label).collect()
}

fn says(text: &str) -> Step<Draw, CardCall> {
    let text = text.to_owned().into();
    Step::Ask(Request::MenuStatus { text })
}

fn lost() -> ApiError {
    ApiError::NoAnswer(Failure::Lost)
}

const READ: CardAnswer = CardAnswer::Flags {
    in_watchlist: true,
    favorite: true,
};
const CLOSES: Step<Draw, CardCall> = Step::Ask(Request::CloseMenu);

// ---- Opening it

#[test]
fn a_title_offers_its_three_flags_at_once() {
    let mut page = page(Kind::Title);
    let steps = page.press(CardPress::Menu);
    let expected = ["Mark as Watched", "Add to Favorites", "Add to Watchlist"];
    assert_eq!(rows(&steps), expected);
}

#[test]
fn a_held_select_offers_the_menu_and_a_short_one_opens_the_card() {
    let mut page = page(Kind::Title);
    let steps = page.press(CardPress::Down);
    let [Step::Wait { timer, ticket, .. }] = steps[..] else {
        panic!("{steps:?}");
    };
    let steps = page.step(page::Event::TimeUp { timer, ticket });
    assert_eq!(rows(&steps).len(), 3);
    // The menu has the focus now, and the key comes up there.
    assert_eq!(page.step(page::Event::HostFocus(false)), []);
    page.step(page::Event::Told(Told::CardMenuLeft));
    assert_eq!(page.press(CardPress::Up), []);

    page.press(CardPress::Down);
    assert_eq!(page.press(CardPress::Up), [Step::Draw(Draw)]);
    assert_eq!(page.step(page::Event::TimeUp { timer, ticket }), []);
}

#[test]
fn another_timer_is_the_pages_own() {
    let mut page = page(Kind::Title);
    assert!(!page.hold_is_over(0, 1));
}

#[test]
fn a_collection_has_no_menu_and_opens_as_the_key_goes_down() {
    let card = Card {
        content_id: "a".into(),
        favorite: true,
        ..Card::default()
    };
    let subject = Subject::title(&card).unwrap();
    assert_eq!((subject.kind, subject.flags.favorite), (Kind::Title, true));
    let collection = Card {
        collection: Some(CollectionTarget {
            id: "a".into(),
            user_collection: false,
            library_id: Some("1".into()),
            creator_profile_id: None,
        }),
        ..card
    };
    assert_eq!(Subject::title(&collection), None);

    let mut page = page(Kind::Title);
    page.card = None;
    assert_eq!(page.press(CardPress::Menu), []);
    assert_eq!(page.press(CardPress::Down), [Step::Draw(Draw)]);
    assert_eq!(page.press(CardPress::Up), []);
}

// ---- What has to be read first

#[test]
fn a_release_opens_with_the_flags_of_its_title_and_what_the_page_says_of_watched() {
    let mut page = page(Kind::Release);
    page.card.as_mut().unwrap().flags.played = true;
    let read = page.begins_to_read();
    assert_eq!((read.name(), read.is_change()), ("a card's flags", false));
    let expected = [
        "Mark as Unwatched",
        "Remove from Favorites",
        "Remove from Watchlist",
    ];
    assert_eq!(rows(&page.answered(read, Ok(READ))), expected);
}

#[test]
fn an_episode_has_no_watchlist() {
    let mut page = page(Kind::Episode);
    let read = page.begins_to_read();
    let expected = ["Mark as Watched", "Remove from Favorites"];
    assert_eq!(rows(&page.answered(read, Ok(READ))), expected);
}

#[test]
fn a_menu_that_is_left_before_its_flags_are_read_does_not_open() {
    let leaves: [fn(&mut OneCard); 3] = [
        // Back, which the layer has.
        |page| {
            let left = page::Event::Told(Told::CardMenuLeft);
            assert_eq!(page.step(left), []);
        },
        |page| assert_eq!(page.press(CardPress::Menu), [CLOSES]),
        |page| assert_eq!(page.step(page::Event::Close), []),
    ];
    for leave in leaves {
        let mut page = page(Kind::Release);
        let read = page.begins_to_read();
        leave(&mut page);
        assert_eq!(page.answered(read, Ok(READ)), []);
        // It can be asked for again.
        page.begins_to_read();
    }
}

#[test]
fn select_opens_the_card_while_the_flags_are_read() {
    let mut page = page(Kind::Release);
    page.begins_to_read();
    assert_eq!(page.press(CardPress::Down), [Step::Draw(Draw)]);
}

#[test]
fn a_hold_that_ends_while_the_flags_are_read_asks_no_second_time() {
    let mut page = page(Kind::Release);
    let steps = page.press(CardPress::Down);
    let [Step::Wait { timer, ticket, .. }] = steps[..] else {
        panic!("{steps:?}");
    };
    page.begins_to_read();
    assert_eq!(page.step(page::Event::TimeUp { timer, ticket }), []);
}

#[test]
fn only_the_last_read_opens_the_menu() {
    let mut page = page(Kind::Release);
    let first = page.begins_to_read();
    page.press(CardPress::Menu);
    let second = page.begins_to_read();
    assert_eq!(page.answered(first, Err(lost())), []);
    assert_eq!(rows(&page.answered(second, Ok(READ))).len(), 3);
}

#[test]
fn flags_that_cannot_be_read_are_said() {
    let mut page = page(Kind::Episode);
    let read = page.begins_to_read();
    let text = "Couldn't load card actions. Try again.";
    let steps = page.answered(read, Err(lost()));
    assert_eq!(steps, [CLOSES, says(text)]);
    // Another viewer came, whose page this isn't.
    let read = page.begins_to_read();
    assert_eq!(page.answered(read, Err(ApiError::Stopped)), [CLOSES]);
}

// ---- What is chosen

#[test]
fn a_change_shows_before_the_server_has_it() {
    let mut page = page(Kind::Title);
    let call = page.changes(CardAction::Watched);
    let expected = Flags {
        played: true,
        clear_progress: true,
        ..flags("a")
    };
    assert_eq!(page.shown, expected);
    let CardCall::Change { flag, .. } = &call else {
        panic!("{call:?}");
    };
    assert_eq!((&*flag.id, flag.flag, flag.on), ("a", Flag::Watched, true));
    assert!(call.is_change());
    assert_eq!(page.answered(call, Ok(CardAnswer::Written)), []);
    assert_eq!(page.shown, expected);
    // Of an episode alone the page wants to know.
    assert_eq!(page.watched, [""; 0]);
}

#[test]
fn a_title_with_a_change_on_its_way_offers_nothing() {
    let mut page = page(Kind::Title);
    let call = page.changes(CardAction::Favorite);
    assert_eq!(page.press(CardPress::Menu), []);
    let other = Subject {
        kind: Kind::Title,
        flags: flags("b"),
    };
    let first = page.card.replace(other);
    assert_eq!(rows(&page.press(CardPress::Menu)).len(), 3);
    page.card = first;
    // Not even once the page was away.
    page.step(page::Event::Close);
    assert_eq!(page.press(CardPress::Menu), []);
    page.answered(call, Ok(CardAnswer::Written));
    assert_eq!(rows(&page.press(CardPress::Menu)).len(), 3);
}

#[test]
fn a_refused_change_is_taken_back_and_said() {
    let texts = [
        (
            lost(),
            "Couldn't update. Network error. Check your connection.",
        ),
        (ApiError::Unreadable, "Couldn't update. Try again."),
        (
            refused(409, None, Some("The list is full.")),
            "Couldn't update. The list is full.",
        ),
    ];
    for (error, text) in texts {
        let mut page = page(Kind::Title);
        let call = page.changes(CardAction::Watchlist);
        assert!(page.shown.in_watchlist);
        assert_eq!(page.answered(call, Err(error)), [says(text)]);
        assert_eq!(page.shown, flags("a"));
        assert_eq!(rows(&page.press(CardPress::Menu)).len(), 3);
    }
}

#[test]
fn a_refusal_after_the_page_has_left_is_taken_back_too() {
    let mut page = page(Kind::Title);
    let call = page.changes(CardAction::Watchlist);
    page.step(page::Event::Close);
    page.answered(call, Err(lost()));
    assert_eq!(page.shown, flags("a"));
}

#[test]
fn a_change_of_another_viewer_is_left_alone() {
    let mut page = page(Kind::Title);
    let call = page.changes(CardAction::Watchlist);
    assert_eq!(page.answered(call, Err(ApiError::Stopped)), []);
    assert!(page.shown.in_watchlist);
}

#[test]
fn the_page_hears_of_an_episode_that_was_watched_once_the_server_has_it() {
    let change = |page: &mut OneCard, action, answer| {
        let read = page.begins_to_read();
        page.answered(read, Ok(READ));
        let call = only_call(page.chooses(action));
        page.answered(call, answer);
    };
    let mut page = page(Kind::Episode);
    change(&mut page, CardAction::Favorite, Ok(CardAnswer::Written));
    change(&mut page, CardAction::Watched, Err(lost()));
    assert_eq!(page.watched, [""; 0]);
    change(&mut page, CardAction::Watched, Ok(CardAnswer::Written));
    assert_eq!(page.watched, ["a"]);
}

#[test]
fn a_choice_counts_once_and_not_after_the_menu_was_left() {
    let mut page = page(Kind::Title);
    page.changes(CardAction::Favorite);
    assert_eq!(page.chooses(CardAction::Watched), []);
    page.card = Some(Subject {
        kind: Kind::Title,
        flags: flags("b"),
    });
    page.press(CardPress::Menu);
    page.step(page::Event::Told(Told::CardMenuLeft));
    assert_eq!(page.chooses(CardAction::Watched), []);
}

#[test]
fn a_change_counts_as_a_write_from_the_press_on() {
    let titles = TitleMemory::default();
    let change = page(Kind::Title).changes(CardAction::Favorite);
    let before = titles.changes();
    let write = change.begin_write(&titles);
    assert!(write.is_some() && titles.changes() > before);
    let read = page(Kind::Release).begins_to_read();
    assert!(read.begin_write(&titles).is_none());
}
