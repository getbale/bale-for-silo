use super::*;
use crate::range_stream::StreamError;

#[test]
fn a_film_opens_in_its_order() {
    for by in READERS {
        let mut film = Film::new();
        let (order, went) = film.plays(by);
        assert_eq!(went, Ok(()));
        assert!(order.is_open());
        assert_eq!(film.opened(), whole(by), "{by:?}");
    }
}

#[test]
fn a_film_isnt_open_before_its_last_step() {
    let mut film = Film::new();
    let cancel = film.cancel.clone();
    let mut order = FilmOrder::default();
    assert!(!order.is_open());
    assert_eq!(
        order.read(&mut film, &cancel, ReadBy::Ffmpeg),
        Ok(ReadBy::Ffmpeg)
    );
    assert!(!order.is_open());
    // Only the reader so far: the captions start before the rest.
    assert_eq!(film.opened(), [Opens::Reader(ReadBy::Ffmpeg)]);
}

#[test]
fn bales_reader_takes_the_place_of_a_packets_library_that_cant() {
    for twist in [Twist::Fails(Failure::refused(-1)), Twist::Panics] {
        let mut film = Film::with(Opens::Reader(ReadBy::Packets), twist);
        let (_, went) = film.plays(ReadBy::Packets);
        assert_eq!(went, Ok(()));
        let mut steps = whole(ReadBy::Ffmpeg);
        steps.insert(0, Opens::Reader(ReadBy::Packets));
        assert_eq!(film.opened(), steps);
    }
}

#[test]
fn what_the_server_refuses_a_packets_library_isnt_asked_for_again() {
    for refusal in [
        Failure::RangeRefused,
        Failure::of_forward(StreamError::Status),
        Failure::of_forward(StreamError::Network),
    ] {
        let step = Opens::Reader(ReadBy::Packets);
        let mut film = Film::with(step, Twist::Fails(refusal));
        assert_eq!(film.plays(ReadBy::Packets).1, Err(refusal));
        assert_eq!(film.opened(), [step]);
    }
}

#[test]
fn a_step_out_of_its_order_does_nothing() {
    let mut film = Film::new();
    let cancel = film.cancel.clone();
    let mut order = FilmOrder::default();
    let early = order.open(&mut film, &cancel, ReadBy::Ffmpeg);
    assert_eq!(early, Err(Failure::OUT_OF_ORDER));
    let (mut order, _) = film.plays(ReadBy::Ffmpeg);
    film.did.clear();
    let twice = order.open(&mut film, &cancel, ReadBy::Ffmpeg);
    assert_eq!(twice, Err(Failure::OUT_OF_ORDER));
    let reader = order.read(&mut film, &cancel, ReadBy::Ffmpeg);
    assert_eq!(reader, Err(Failure::OUT_OF_ORDER));
    assert!(film.did.is_empty());
    assert!(order.is_open());
}
