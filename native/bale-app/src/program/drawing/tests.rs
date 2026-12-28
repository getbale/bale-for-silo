use super::*;

fn open() -> Drawing {
    let mut drawing = Drawing::default();
    assert_eq!(drawing.start(true), Do::Open);
    drawing.opened(true);
    drawing
}

#[test]
fn the_first_page_opens_once() {
    let mut drawing = open();
    // The viewer starts the program again while it runs.
    assert_eq!(drawing.start(true), Do::Nothing);
    assert_eq!(drawing.resized(), Do::Resize);
    assert!(drawing.is_open() && !drawing.has_failed());
}

#[test]
fn it_waits_for_a_size() {
    let mut drawing = Drawing::default();
    assert_eq!(drawing.resized(), Do::Nothing);
    assert_eq!(drawing.start(false), Do::Nothing);
    assert_eq!(drawing.resized(), Do::Open);
}

#[test]
fn a_window_that_cannot_draw_says_so_after_each_retry() {
    let mut drawing = Drawing::default();
    drawing.start(true);
    drawing.opened(false);
    assert!(drawing.has_failed());
    // Another size is no reason to try again under what is said.
    assert_eq!(drawing.resized(), Do::Nothing);
    assert_eq!(drawing.retry(), Do::Open);
    drawing.opened(false);
    assert!(drawing.has_failed());
    assert_eq!(drawing.retry(), Do::Open);
    drawing.opened(true);
    assert!(!drawing.has_failed() && drawing.is_open());
}

#[test]
fn a_page_that_cannot_be_drawn_is_told_until_it_goes() {
    let mut drawing = open();
    drawing.cannot_draw(Some(1));
    drawing.cannot_draw(Some(2));
    drawing.is_not_undrawn(1);
    assert!(drawing.has_failed());
    drawing.is_not_undrawn(2);
    assert!(!drawing.has_failed());

    // One that comes shows that something can be drawn.
    drawing.cannot_draw(None);
    drawing.is_not_undrawn(3);
    assert!(!drawing.has_failed());

    drawing.cannot_draw(Some(3));
    assert_eq!(drawing.retry(), Do::OpenAgain);
    assert!(!drawing.has_failed());
}

/// The words of the app in C# (PageOpenFailure).
#[test]
fn it_says_what_the_pages_say() {
    assert_eq!((HEADING, RETRY), ("This page couldn't open", "Retry"));
}
