use super::*;

const PLAYER: u64 = 7;
const LB: i32 = 200;
const RB: i32 = 199;
const MENU: i32 = 207;
const NAVIGATION_ACCEPT: i32 = 142;
const DPAD_DOWN: i32 = 204;

/// A window that writes down who heard of what.
#[derive(Default)]
struct Window {
    place: Where,
    is_fading: bool,
    has_player: bool,
    /// Who has a use for a key.
    takers: Vec<&'static str>,
    heard: Vec<String>,
}

impl Window {
    fn on(focus: Place, reads: Holder) -> Self {
        Self {
            place: Where {
                focus: Some(focus),
                reads,
                page: Some(false),
            },
            has_player: focus != Place::Pages,
            takers: vec!["back"],
            ..Self::default()
        }
    }

    fn page() -> Self {
        Self::on(Place::Pages, Holder::Page)
    }

    fn hears(&mut self, who: &'static str, what: String) -> bool {
        self.heard.push(format!("{who}{what}"));
        self.takers.contains(&who)
    }

    fn take(&mut self) -> Vec<String> {
        std::mem::take(&mut self.heard)
    }

    /// Who heard of this press, without the first thing that always does.
    fn press(&mut self, key: i32) -> (bool, Vec<String>) {
        let is_used = Keys::default().key(press(key), 0, self);
        let heard = self.take();
        assert_eq!(heard[0], "pressed");
        (is_used, heard[1..].to_vec())
    }
}

fn said(key: Key) -> String {
    let what = match (key.is_down, key.is_repeat) {
        (true, false) => "",
        (true, true) => " held",
        (false, _) => " up",
    };
    format!(" {}/{}{what}", key.key, key.original)
}

impl Hearers for Window {
    fn place(&self) -> Where {
        self.place
    }

    fn pressed(&mut self) {
        self.heard.push("pressed".into());
    }

    fn drops(&mut self, is_back: bool) -> bool {
        self.is_fading && !(is_back && self.has_player)
    }

    fn give(&mut self, key: Key) -> bool {
        self.hears("pages", said(key))
    }

    fn give_player(&mut self, key: Key) -> bool {
        self.has_player && self.hears("player", said(key))
    }

    fn give_controls(&mut self, player: u64, key: Key) -> bool {
        assert_eq!(player, PLAYER);
        self.hears("controls", said(key))
    }

    fn back(&mut self) -> bool {
        self.hears("back", String::new())
    }

    fn log(&mut self, line: &str) {
        self.heard.push(format!("log {line}"));
    }
}

fn press(key: i32) -> Pressed {
    Pressed {
        key,
        is_down: true,
        was_down: false,
    }
}

fn hold(key: i32) -> Pressed {
    Pressed {
        was_down: true,
        ..press(key)
    }
}

fn release(key: i32) -> Pressed {
    Pressed {
        is_down: false,
        ..hold(key)
    }
}

/// RemapVirtualKeyTests.cpp's own table, for every key that there is.
#[test]
fn keys_stand_for_what_xaml_made_of_them() {
    let others = [
        (195, 32),
        (196, 27),
        (203, 38),
        (204, 40),
        (205, 37),
        (206, 39),
        (211, 38),
        (212, 40),
        (213, 39),
        (214, 37),
    ];
    for key in 0..300 {
        let other = others.iter().find(|(itself, _)| *itself == key);
        assert_eq!(stands_for(key), other.map_or(key, |(_, other)| *other));
    }
}

#[test]
fn a_page_with_the_focus_gets_both_names_of_a_key() {
    let mut window = Window::page();
    window.takers.push("pages");
    let used = |heard: &str| (true, vec![heard.to_owned()]);
    assert_eq!(window.press(DPAD_DOWN), used("pages 40/204"));
    assert_eq!(window.press(GAMEPAD_A), used("pages 32/195"));
    assert!(Keys::default().key(hold(DPAD_DOWN), 0, &mut window));
    assert!(Keys::default().key(release(DPAD_DOWN), 0, &mut window));
    let heard = window.take();
    assert_eq!(heard, ["pressed", "pages 40/204 held", "pages 40/204 up"]);
}

#[test]
fn a_key_that_nobody_uses_is_the_systems() {
    assert_eq!(
        Window::page().press(65),
        (false, vec!["pages 65/65".into()])
    );
    let mut nothing = Window::default();
    assert_eq!(nothing.press(65), (false, Vec::new()));
}

#[test]
fn while_pages_fade_only_back_gets_through_and_only_to_a_player() {
    let mut window = Window::page();
    window.is_fading = true;
    for key in [GAMEPAD_A, GAMEPAD_B] {
        assert_eq!(window.press(key), (true, Vec::new()));
        assert!(Keys::default().key(release(key), 0, &mut window));
        assert!(window.take().is_empty());
    }
    let mut window = Window::on(Place::Player(PLAYER), Holder::Page);
    window.is_fading = true;
    assert_eq!(window.press(GAMEPAD_A), (true, Vec::new()));
    let (is_used, heard) = window.press(GAMEPAD_B);
    assert!(is_used);
    assert_eq!(heard.last().unwrap(), "back");
}

#[test]
fn what_is_open_over_the_pages_has_a_key_before_the_player() {
    let mut window = Window::on(Place::Pages, Holder::Layer);
    window.has_player = true;
    assert_eq!(window.press(LEFT), (false, vec!["pages 37/37".into()]));
    // Nothing is paged under it, nor told to the player.
    assert_eq!(window.press(LB), (true, vec!["pages 200/200".into()]));
    assert!(Keys::default().key(release(LB), 0, &mut window));
    assert_eq!(window.take(), ["pages 200/200 up"]);
}

#[test]
fn a_back_that_the_layer_leaves_goes_on() {
    let mut window = Window::on(Place::Pages, Holder::Layer);
    let heard = [
        "pages 27/196",
        "log back: key=Escape original=GamepadB",
        "back",
    ];
    assert_eq!(window.press(GAMEPAD_B).1, heard);
}

#[test]
fn the_player_comes_before_its_controls() {
    let mut window = Window::on(Place::Controls(PLAYER), Holder::Page);
    let both = vec!["player 40/204".into(), "controls 40/204".into()];
    assert_eq!(window.press(DPAD_DOWN), (false, both));
    window.takers.push("player");
    let only = vec!["player 40/204".into()];
    assert_eq!(window.press(DPAD_DOWN), (true, only));
}

#[test]
fn select_is_not_space_for_the_player() {
    let mut window = Window::on(Place::Controls(PLAYER), Holder::Page);
    let heard = window.press(GAMEPAD_A).1;
    assert_eq!(heard, ["player 195/195", "controls 32/195"]);
    let heard = window.press(NAVIGATION_ACCEPT).1;
    assert_eq!(heard, ["player 142/142", "controls 142/142"]);
    assert_eq!(window.press(SPACE).1[0], "player 32/32");
}

#[test]
fn the_shoulders_are_a_pages_and_the_other_page_keys_nobodys() {
    let mut window = Window::page();
    for key in [LB, RB] {
        assert_eq!(window.press(key).1, [format!("pages {key}/{key}")]);
    }
    for key in [LEFT_TRIGGER, RIGHT_TRIGGER, PAGE_UP, PAGE_DOWN] {
        assert_eq!(window.press(key), (true, Vec::new()));
    }
    // Not on the shell's bar, nor before there is a page.
    window.place.reads = Holder::Bar;
    assert_eq!(window.press(LB), (true, Vec::new()));
    window.place.reads = Holder::Page;
    window.place.page = None;
    assert_eq!(window.press(LB), (true, Vec::new()));
    // The player hears of all of them first.
    let mut window = Window::on(Place::Player(PLAYER), Holder::Page);
    let heard = window.press(LEFT_TRIGGER);
    assert_eq!(heard, (true, vec!["player 201/201".into()]));
}

#[test]
fn letting_go_of_a_page_key_is_not_swallowed() {
    let mut window = Window::page();
    assert!(!Keys::default().key(release(LEFT_TRIGGER), 0, &mut window));
    assert_eq!(window.take(), ["pages 201/201 up"]);
}

#[test]
fn a_held_back_does_nothing_more_on_a_page() {
    let mut window = Window::page();
    assert!(Keys::default().key(hold(GAMEPAD_B), 0, &mut window));
    assert_eq!(window.take(), ["pressed", "pages 27/196 held"]);
    // A title's page has always taken it, and so has the player.
    for page in [Some(true), None] {
        window.place.page = page;
        assert!(Keys::default().key(hold(GAMEPAD_B), 0, &mut window));
        assert_eq!(window.take().last().unwrap(), "back");
    }
}

#[test]
fn escape_and_backspace_go_back_and_a_remotes_keys_leave_it_to_the_system() {
    let mut window = Window::page();
    let heard = |name: &str| [format!("log back: key={name}"), "back".to_owned()];
    assert_eq!(window.press(ESCAPE).1[1..], heard("Escape original=Escape"));
    assert_eq!(window.press(BACKSPACE).1[1..], heard("Back original=Back"));
    for key in [NAVIGATION_CANCEL, GO_BACK, MENU] {
        assert_eq!(
            window.press(key),
            (false, vec![format!("pages {key}/{key}")])
        );
    }
}

// ---- One press is one Back

#[test]
fn back_that_comes_as_a_key_only_is_one() {
    let mut window = Window::page();
    let mut keys = Keys::default();
    assert!(keys.key(press(GAMEPAD_B), 0, &mut window));
    keys.key(release(GAMEPAD_B), 90, &mut window);
    let backs = window
        .take()
        .iter()
        .filter(|heard| *heard == "back")
        .count();
    assert_eq!(backs, 1);
}

#[test]
fn back_that_comes_as_a_key_and_from_the_system_is_one() {
    let same = ["log back: system, the same press as the key before"];
    let mut window = Window::page();
    let mut keys = Keys::default();
    keys.key(press(GAMEPAD_B), 0, &mut window);
    window.take();
    keys.system_back(5, &mut window);
    assert_eq!(window.take(), same);
    // Also after a long press, when it is let go.
    keys.system_back(5000, &mut window);
    assert_eq!(window.take(), same);
    keys.key(release(GAMEPAD_B), 5000, &mut window);
    window.take();
    keys.system_back(5499, &mut window);
    assert_eq!(window.take(), same);
    keys.system_back(5500, &mut window);
    assert_eq!(window.take(), ["log back: system", "back"]);
}

#[test]
fn a_page_that_used_the_key_gets_no_system_back_for_it() {
    let mut window = Window::page();
    window.takers.push("pages");
    let mut keys = Keys::default();
    keys.key(press(GAMEPAD_B), 0, &mut window);
    assert_eq!(window.take(), ["pressed", "pages 27/196"]);
    keys.system_back(1, &mut window);
    assert_eq!(window.take().len(), 1);
}

#[test]
fn back_that_comes_from_the_system_only_is_one() {
    let mut window = Window::page();
    let mut keys = Keys::default();
    keys.system_back(1000, &mut window);
    assert_eq!(window.take(), ["log back: system", "back"]);
    // The key of a remote's Back that nobody used says nothing of it.
    assert!(!keys.key(press(GO_BACK), 2000, &mut window));
    window.take();
    keys.system_back(2001, &mut window);
    assert_eq!(window.take(), ["log back: system", "back"]);
}

#[test]
fn two_quick_presses_are_two() {
    let mut window = Window::page();
    let mut keys = Keys::default();
    for at in [0, 200] {
        keys.key(press(GAMEPAD_B), at, &mut window);
        keys.key(release(GAMEPAD_B), at + 90, &mut window);
        assert!(window.take().contains(&"back".to_owned()));
    }
}

/// The system would close Bale for one that is left to it.
#[test]
fn a_back_that_nothing_has_a_use_for_ends_here() {
    let mut window = Window::page();
    window.takers.clear();
    let mut keys = Keys::default();
    keys.system_back(0, &mut window);
    let nothing = "log back: nothing has a use for it";
    assert_eq!(window.take(), ["log back: system", "back", nothing]);
    assert!(keys.key(press(GAMEPAD_B), 9000, &mut window));
    assert_eq!(window.take().last().unwrap(), nothing);
}
