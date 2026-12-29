use super::*;
use crate::range_stream::StreamError;

#[test]
fn whatever_fails_ends_the_opening_there() {
    let failure = Failure::refused(-5);
    for by in [ReadBy::Ffmpeg, ReadBy::Windows] {
        let steps = whole(by);
        for (place, &step) in steps.iter().enumerate() {
            for (twist, told) in [
                (Twist::Fails(failure), failure),
                (Twist::Panics, Failure::Panicked),
            ] {
                let mut film = Film::with(step, twist);
                let (mut order, went) = film.plays(by);
                assert_eq!(went, Err(told), "{step:?}");
                assert!(!order.is_open());
                assert_eq!(film.opened(), steps[..=place]);
                assert_eq!(film.closes(&mut order), CLOSING, "{step:?}");
            }
        }
    }
}

#[test]
fn packets_that_ffmpeg_cant_open_ask_for_another_mount_without_them() {
    let failure = Failure::refused(-5);
    let mut film = Film::with(Opens::Source, Twist::Fails(failure));
    assert_eq!(film.plays(ReadBy::Packets).1, Err(Failure::PacketsRefused));
    // A later failure is the film's own.
    let mut film = Film::with(Opens::Engine, Twist::Fails(failure));
    assert_eq!(film.plays(ReadBy::Packets).1, Err(failure));
}

#[test]
fn a_place_without_media_is_the_films_end() {
    let failure = Failure::refused(-5);
    for by in [ReadBy::Ffmpeg, ReadBy::Packets] {
        let mut film = Film::with(Opens::Source, Twist::Fails(failure));
        film.has_no_media = true;
        assert_eq!(film.plays(by).1, Err(Failure::EmptyTail));
    }
    // The packets' library has looked before it answers; FFmpeg isn't asked at all.
    let mut film = Film::new();
    film.has_no_media = true;
    assert_eq!(film.plays(ReadBy::Packets).1, Err(Failure::EmptyTail));
    assert_eq!(film.opened(), [Opens::Reader(ReadBy::Packets)]);
    // Any other failure stays what it is.
    let mut film = Film::with(Opens::Decoders, Twist::Fails(failure));
    film.has_no_media = true;
    assert_eq!(film.plays(ReadBy::Ffmpeg).1, Err(failure));
}

#[test]
fn the_server_is_told_the_numbers_it_always_was() {
    let number = |failure: Failure| format!("0x{:08X}", failure.hresult());
    let audio = Failure::Audio {
        decoder_unsupported: true,
    };
    assert_eq!(number(Failure::Unplayable("")), "0x80131501");
    assert_eq!(number(audio), "0x80131500");
    assert_eq!(number(Failure::RangeRefused), "0x80131500");
    assert_eq!(number(Failure::refused(-2_147_467_259)), "0x80004005");
    assert_eq!(number(Failure::Engine { hresult: 5 }), "0x00000005");
    for silent in [
        Failure::Cancelled,
        Failure::EmptyTail,
        Failure::PacketsRefused,
    ] {
        assert_eq!(silent.hresult(), 0);
    }
}

#[test]
fn only_a_lost_connection_is_the_networks_fault() {
    for error in [
        StreamError::Status,
        StreamError::Network,
        StreamError::Unauthorized,
    ] {
        assert!(Failure::of_file(error).is_network(), "{error:?}");
        assert!(Failure::of_forward(error).is_network(), "{error:?}");
    }
    assert!(Failure::of_file(StreamError::ShortBody).is_network());
    assert!(!Failure::of_file(StreamError::Disposed).is_network());
    assert!(!Failure::of_file(StreamError::NoLength).is_network());
    assert!(!Failure::Engine { hresult: -1 }.is_network());
    assert!(!Failure::Panicked.is_network());
    // The server won't continue a remux here. The page asks it for the place once more.
    let refused = Failure::of_forward(StreamError::RangeRefused);
    assert_eq!(refused, Failure::RangeRefused);
    assert!(refused.is_network());
}

/// Only a connection comes back by itself.
#[test]
fn a_lost_connection_is_none_that_the_server_refused() {
    for error in [StreamError::Network, StreamError::ShortBody] {
        assert!(Failure::of_file(error).is_lost_connection(), "{error:?}");
    }
    for error in [
        StreamError::Status,
        StreamError::Unauthorized,
        StreamError::Busy,
        StreamError::Disposed,
        StreamError::NoLength,
    ] {
        assert!(!Failure::of_file(error).is_lost_connection(), "{error:?}");
    }
    assert!(!Failure::RangeRefused.is_lost_connection());
    assert!(!Failure::refused(-1).is_lost_connection());
}
