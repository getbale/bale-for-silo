use crate::film_order::watch::Runs;
use crate::film_order::{Asked, Shown};

#[test]
fn a_command_shows_at_once() {
    let mut shown = Shown::default();
    assert_eq!(shown.runs(), Runs::Opening);
    assert!(shown.asks(true, true).1);
    assert_eq!(shown.runs(), Runs::Playing);
    assert!(shown.asks(false, true).1);
    assert_eq!(shown.runs(), Runs::Paused);
    // Nothing to show yet, or a seek under way.
    assert!(shown.asks(true, false).1);
    assert_eq!(shown.runs(), Runs::Buffering);
    assert!(!shown.asks(true, false).1);
}

#[test]
fn a_look_from_before_the_command_says_nothing() {
    let mut shown = Shown::default();
    assert!(shown.saw(Runs::Paused, Asked::NOTHING));
    assert!(!shown.saw(Runs::Paused, Asked::NOTHING));
    let (plays, _) = shown.asks(true, true);
    assert!(!shown.saw(Runs::Paused, Asked::NOTHING));
    assert_eq!(shown.runs(), Runs::Playing);
    let (pauses, _) = shown.asks(false, true);
    assert!(!shown.saw(Runs::Playing, plays));
    assert_eq!(shown.runs(), Runs::Paused);
    // The engine has the last word again.
    assert!(shown.saw(Runs::Buffering, pauses));
    assert_eq!(shown.runs(), Runs::Buffering);
}
