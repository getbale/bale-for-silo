//! A panic anywhere in the flows ends the visit, and leaves nothing behind.

use super::bench::Bench;
use super::plans::Delivery;
use crate::player_face::request::Request;
use crate::player_flow::films::FilmNews;
use crate::player_flow::order::{Event, Leave};

/// A visit in which much happens. Its panics come when that many orders have gone out.
fn visit(panics_at: &[usize], end: fn() -> Event) -> Bench {
    let mut bench = Bench::delivering(Delivery::Remux);
    bench.is_guarded = true;
    bench.world.panics_at = panics_at.iter().copied().collect();
    bench.send(Event::Loaded);
    bench.pass(2_000);
    for step in [
        (|bench| bench.ask(Request::SeekTo(900.0))) as fn(&mut Bench),
        |bench| bench.ask(Request::PickAudio(1)),
        |bench| {
            if !bench.world.films.is_empty() {
                bench.hear(FilmNews::Broke);
            }
        },
        |bench| {
            if bench.is_due("watch") {
                bench.end_session(None);
            }
        },
    ] {
        step(&mut bench);
        bench.pass(1_000);
    }
    bench.send(end());
    bench.pass(1_000);
    bench
}

fn count_of_orders() -> usize {
    let bench = visit(&[], || Event::Back);
    assert_eq!(bench.world.panicked, 0);
    bench.world.trace.len()
}

#[test]
fn a_panic_at_any_order_ends_the_visit_in_order() {
    for at in 1..=count_of_orders() {
        let bench = visit(&[at], || Event::Back);
        assert_eq!(bench.world.panicked, 1, "{at}");
        assert!(bench.did("player: flows failed; closing"), "{at}");
        assert!(bench.did("LeaveWindow"), "{at}: {:#?}", bench.world.trace);
    }
}

/// The ordinary end panics too.
#[test]
fn a_second_panic_leaves_nothing_behind_either() {
    for at in (1..=count_of_orders()).step_by(3) {
        for after in [1, 5, 9, 14, 20] {
            let bench = visit(&[at, at + after], || Event::Back);
            assert!(
                bench.did("LeaveWindow"),
                "{at} {after}: {:#?}",
                bench.world.trace
            );
        }
    }
}

#[test]
fn windows_is_always_answered() {
    let before = visit(&[], || Event::LeaveScreen).world.trace.len();
    for at in 1..before + 40 {
        let bench = visit(&[at], || Event::Suspend(Leave::Suspended));
        assert!(bench.did("finish leave Suspended"), "{at}");
    }
}

#[test]
fn the_viewer_reads_that_it_did_not_work() {
    let bench = visit(&[60], || Event::Back);
    bench.assert_order(&[
        "player: flows failed; closing",
        "Toast(\"This couldn't open\")",
        "controls RecordReturn",
        "release idle",
        "LeaveWindow",
    ]);
}
