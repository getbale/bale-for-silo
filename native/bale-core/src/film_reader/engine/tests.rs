use super::*;
use std::sync::mpsc::channel;

#[test]
fn about_25_seconds_of_the_film_are_read_ahead() {
    let hours = |hours: u64| Some(Duration::from_secs(hours * 3600));
    // 40 Mbit/s for two hours.
    assert_eq!(read_ahead(36_000_000_000, hours(2)), 125_000_000);
    // A small film gets more, a huge one less, and one of unknown length the most.
    assert_eq!(read_ahead(700_000_000, hours(2)), 32 << 20);
    assert_eq!(read_ahead(90_000_000_000, hours(2)), 180 << 20);
    for duration in [None, Some(Duration::ZERO)] {
        assert_eq!(read_ahead(1 << 40, duration), 180 << 20);
    }
}

#[test]
fn a_rejected_sign_in_waits_for_the_owners_callback() {
    let login = Login::default();
    let (asked, asks) = channel();
    login.rejected(3);
    assert!(login.set(Box::new(move |generation| asked.send(generation).unwrap())));
    login.rejected(4);
    assert_eq!(asks.try_iter().collect::<Vec<_>>(), [3, 4]);
}

#[test]
fn a_closed_film_asks_nobody() {
    let login = Login::default();
    let (asked, asks) = channel();
    login.close();
    login.rejected(1);
    assert!(!login.set(Box::new(move |generation| asked.send(generation).unwrap())));
    login.rejected(2);
    assert_eq!(asks.try_iter().count(), 0);
}
