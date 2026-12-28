//! What the host reads of each piece of news.

use std::cell::RefCell;

use super::*;

type Read = (u64, i32, i32, i32, u32, f64, Vec<i32>, usize);

thread_local! {
    static HEARD: RefCell<Vec<Read>> = const { RefCell::new(Vec::new()) };
}

extern "C" fn hear(notice: *const Notice) {
    // SAFETY: `give` lends a live notice.
    let notice = unsafe { &*notice };
    // Only the streams of an opened film are numbers.
    let numbers = if notice.kind == 2 && notice.count > 0 {
        // SAFETY: as above, with `count` numbers.
        unsafe { std::slice::from_raw_parts(notice.data.cast::<i32>(), notice.count) }.to_vec()
    } else {
        Vec::new()
    };
    HEARD.with_borrow_mut(|heard| {
        heard.push((
            notice.film,
            notice.kind,
            notice.detail,
            notice.code,
            notice.flags,
            notice.value,
            numbers,
            notice.count,
        ));
    });
}

fn given(news: News) -> Read {
    news.give(7, hear);
    HEARD.take().pop().unwrap()
}

#[test]
fn an_opened_film_names_its_subtitles() {
    let news = News::Opened {
        subtitles: vec![4, 9],
        is_rav1g: true,
    };
    assert_eq!(given(news), (7, 2, 0, 0, 1, 0.0, vec![4, 9], 2));
    let news = News::Opened {
        subtitles: Vec::new(),
        is_rav1g: false,
    };
    assert_eq!(given(news), (7, 2, 0, 0, 0, 0.0, vec![], 0));
}

#[test]
fn every_failure_keeps_its_kind_its_number_and_whose_it_was() {
    let refused = |hresult, is_network| Failure::Refused {
        hresult,
        is_network,
    };
    let audio = |decoder_unsupported| Failure::Audio {
        decoder_unsupported,
    };
    for (failure, detail, flags) in [
        (Failure::Cancelled, 1, 0),
        (Failure::RangeRefused, 2, NETWORK),
        (Failure::EmptyTail, 3, 0),
        (Failure::PacketsRefused, 4, 0),
        (Failure::Unplayable("why"), 5, 0),
        (audio(true), 6, DECODER),
        (audio(false), 6, 0),
        (refused(-5, true), 7, NETWORK),
        (refused(-5, false), 7, 0),
        (Failure::Engine { hresult: -6 }, 8, 0),
        (Failure::Panicked, 9, 0),
    ] {
        let was_engine = matches!(failure, Failure::Engine { .. });
        let read = given(News::NotOpened {
            failure,
            was_engine,
        });
        let flags = flags | if was_engine { WAS_ENGINE } else { 0 };
        assert_eq!(
            (read.1, read.2, read.3, read.4),
            (3, detail, failure.hresult(), flags),
            "{failure:?}"
        );
        let read = given(News::Audio(Picked::Failed(failure)));
        assert_eq!((read.1, read.2), (16, detail), "{failure:?}");
    }
    let read = given(News::NotOpened {
        failure: Failure::Unplayable("why"),
        was_engine: false,
    });
    assert_eq!(read.7, 3);
}

#[test]
fn an_engine_that_breaks_is_the_decoders_fault_and_a_wrong_picture_is_nobodys() {
    let broke = given(News::Broke);
    assert_eq!((broke.1, broke.3, broke.4), (4, FAILED, DECODER));
    let wrong = given(News::WrongPicture);
    assert_eq!((wrong.1, wrong.3, wrong.4), (5, 0, 0));
}

#[test]
fn the_rest_says_one_thing_each() {
    let short = |news| {
        let read = given(news);
        (read.1, read.2, read.3, read.4, read.5, read.7)
    };
    let opened = News::ReaderOpened { starts_at: 6.0 };
    assert_eq!(short(opened), (1, 0, 0, 0, 6.0, 0));
    assert_eq!(short(News::Runs(Runs::Paused)), (6, 4, 0, 0, 0.0, 0));
    assert_eq!(short(News::PictureSize), (7, 0, 0, 0, 0.0, 0));
    assert_eq!(short(News::WaitBegan(1.5)), (8, 0, 0, 0, 1.5, 0));
    assert_eq!(short(News::WaitEnded(2.5)), (9, 0, 0, 0, 2.5, 0));
    assert_eq!(short(News::SeekLanded), (10, 0, 0, 0, 0.0, 0));
    assert_eq!(short(News::SeekRefused(-3)), (11, 0, -3, 0, 0.0, 0));
    assert_eq!(short(News::Ended), (12, 0, 0, 0, 0.0, 0));
    let button = News::Button(Button::Forward);
    assert_eq!(short(button), (13, 3, 0, 0, 0.0, 0));
    let plays = News::Audio(Picked::Plays { is_fed: true });
    assert_eq!(short(plays), (14, 0, 0, FED, 0.0, 0));
    let reopens = News::Audio(Picked::Reopens { from: 2 });
    assert_eq!(short(reopens), (15, 0, 0, 0, 0.0, 2));
}
