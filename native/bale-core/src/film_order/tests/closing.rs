use std::sync::mpsc::channel;
use std::thread;
use std::time::Duration;

use super::*;

#[test]
fn a_film_closes_in_its_order_once() {
    for by in READERS {
        let mut film = Film::new();
        let (mut order, _) = film.plays(by);
        assert_eq!(film.closes(&mut order), CLOSING);
        assert!(!order.is_open());
        assert!(film.cancel.is_cancelled());
        assert_eq!(film.closes(&mut order), []);
    }
}

#[test]
fn a_reader_without_a_film_is_closed_too() {
    let mut film = Film::new();
    let cancel = film.cancel.clone();
    let mut order = FilmOrder::default();
    assert!(order.read(&mut film, &cancel, ReadBy::Ffmpeg).is_ok());
    assert_eq!(film.closes(&mut order), CLOSING);
}

#[test]
fn a_part_that_panics_doesnt_keep_the_others() {
    for step in CLOSING {
        let mut film = Film::new();
        let (mut order, _) = film.plays(ReadBy::Ffmpeg);
        film.twists.push((Did::Close(step), Twist::Panics));
        assert_eq!(film.closes(&mut order), CLOSING, "{step:?}");
    }
}

#[test]
fn a_closed_film_opens_nothing() {
    let mut film = Film::new();
    let cancel = film.cancel.clone();
    let mut order = FilmOrder::default();
    film.closes(&mut order);
    film.did.clear();
    let reader = order.read(&mut film, &cancel, ReadBy::Ffmpeg);
    assert_eq!(reader, Err(Failure::Cancelled));
    let opened = order.open(&mut film, &cancel, ReadBy::Ffmpeg);
    assert_eq!(opened, Err(Failure::Cancelled));
    assert!(film.did.is_empty());
}

/// The picture of the second film ends at once, but its memory waits for the first one's.
#[test]
fn films_give_their_memory_back_one_after_another() {
    struct Tells(std::sync::mpsc::Sender<Closes>);
    impl Parts for Tells {
        fn open(&mut self, _: Opens) -> Result<(), Failure> {
            Ok(())
        }
        fn close(&mut self, step: Closes) {
            let _ = self.0.send(step);
        }
        fn has_no_media(&self) -> bool {
            false
        }
    }
    let turns = Arc::new(Turns::default());
    let first = turns.take();
    let second = turns.take();
    let (tells, told) = channel();
    let closing = thread::spawn(move || {
        let mut order = FilmOrder::default();
        order.close(&mut Tells(tells), &Cancel::default(), second);
    });
    let next = |wait| told.recv_timeout(Duration::from_millis(wait)).ok();
    for step in &CLOSING[..4] {
        assert_eq!(next(10_000), Some(*step));
    }
    assert_eq!(next(100), None);
    first.wait();
    drop(first);
    for step in &CLOSING[4..] {
        assert_eq!(next(10_000), Some(*step));
    }
    assert!(closing.join().is_ok());
    // Nobody is left to wait for.
    turns.take().wait();
}
