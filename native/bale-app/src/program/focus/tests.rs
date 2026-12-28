use super::*;

const PAGES: Option<Place> = Some(Place::Pages);
const FILM: Option<Place> = Some(Place::Player(1));
const CONTROLS: Option<Place> = Some(Place::Controls(1));

/// A player on screen, with the focus.
fn playing() -> Focus {
    let mut focus = Focus::default();
    focus.pages_take();
    focus.player_comes(1);
    focus.player_is_there();
    focus
}

fn with_controls() -> Focus {
    let mut focus = playing();
    focus.show_controls(true);
    focus.let_controls(true);
    focus.controls_take();
    focus
}

#[test]
fn a_player_takes_the_focus_once_it_is_there() {
    let mut focus = Focus::default();
    assert_eq!(focus.has(), None);
    focus.pages_take();
    focus.player_comes(1);
    assert_eq!(focus.has(), PAGES);
    focus.player_is_there();
    assert_eq!(focus.has(), FILM);
    // And keeps it.
    focus.pages_take();
    assert_eq!(focus.has(), FILM);
}

#[test]
fn the_controls_take_it_as_soon_as_they_can() {
    let mut focus = playing();
    focus.controls_take();
    focus.show_controls(true);
    assert_eq!(focus.has(), FILM);
    focus.let_controls(true);
    assert_eq!(focus.has(), CONTROLS);
    focus.player_takes();
    assert_eq!(focus.has(), FILM);
}

#[test]
fn a_newer_wish_ends_the_one_before() {
    let mut focus = playing();
    focus.controls_take();
    focus.player_takes();
    focus.show_controls(true);
    focus.let_controls(true);
    assert_eq!(focus.has(), FILM);
}

#[test]
fn controls_that_are_hidden_lose_it() {
    let mut focus = with_controls();
    focus.let_controls(false);
    assert_eq!(focus.has(), CONTROLS);
    focus.show_controls(false);
    assert_eq!(focus.has(), FILM);
}

#[test]
fn what_opens_over_the_player_borrows_it() {
    let mut focus = with_controls();
    focus.layer_takes();
    focus.pages_take();
    assert_eq!(focus.has(), PAGES);
    focus.layer_takes();
    focus.layer_gives_back();
    assert_eq!(focus.has(), CONTROLS);
    // It is over: a second end changes nothing.
    focus.layer_gives_back();
    assert_eq!(focus.has(), CONTROLS);
}

#[test]
fn what_the_player_wants_meanwhile_waits() {
    let mut focus = with_controls();
    focus.layer_takes();
    focus.pages_take();
    focus.player_takes();
    assert_eq!(focus.has(), PAGES);
    focus.layer_gives_back();
    assert_eq!(focus.has(), FILM);

    // Its controls went, and nobody asked for anything else.
    let mut focus = with_controls();
    focus.layer_takes();
    focus.pages_take();
    focus.show_controls(false);
    focus.layer_gives_back();
    assert_eq!(focus.has(), FILM);
}

#[test]
fn over_the_pages_the_focus_stays_where_it_is() {
    let mut focus = Focus::default();
    focus.pages_take();
    focus.layer_takes();
    focus.pages_take();
    focus.layer_gives_back();
    assert_eq!(focus.has(), PAGES);
}

#[test]
fn a_player_that_is_left_keeps_it_until_something_takes_it() {
    let mut focus = with_controls();
    focus.player_leaves();
    assert_eq!(focus.has(), CONTROLS);
    focus.player_comes(2);
    // What it still asks for is not the next one's.
    focus.player_is_there();
    assert_eq!(focus.has(), Some(Place::Player(2)));
    focus.player_is_gone(1);
    assert_eq!(focus.has(), Some(Place::Player(2)));

    let mut focus = playing();
    focus.player_leaves();
    focus.player_is_gone(1);
    assert_eq!(focus.has(), None);
    focus.pages_take();
    assert_eq!(focus.has(), PAGES);
}

#[test]
fn a_change_is_told_once() {
    let mut focus = Focus::default();
    assert_eq!(focus.moved(), Moved::default());
    focus.pages_take();
    let moved = |from, to| Moved { from, to };
    assert_eq!(focus.moved(), moved(None, PAGES));
    assert_eq!(focus.moved(), Moved::default());
    focus.player_comes(1);
    focus.player_is_there();
    assert_eq!(focus.moved(), moved(PAGES, FILM));
}
