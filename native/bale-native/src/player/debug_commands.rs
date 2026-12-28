//! What the debug server in Rust has the player do. The answer comes when it is done, which may take a while. On the window's
//! thread, but for whoever waits for the answer.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::mpsc::Sender;

use bale_app::debug_server::answer::Answer;
use bale_app::player_flow::debug::{Command, NO_PIPELINE};
use bale_app::player_flow::order::{Event, Number};

use super::{happen, visit};

/// The host counts its own commands from one.
const FIRST: Number = 1 << 32;

struct Waits {
    player: u64,
    answer: Sender<Answer>,
}

#[derive(Default)]
struct Waiting {
    begun: u64,
    by_number: HashMap<Number, Waits>,
}

thread_local! {
    static WAITING: RefCell<Waiting> = RefCell::default();
}

/// A visit that is over, or ends before it is done, answers that there is no player.
pub fn command(player: u64, command: Command, answer: Sender<Answer>) {
    if visit(player).is_none() {
        return no_player(&answer);
    }
    let number = WAITING.with_borrow_mut(|waiting| {
        let number = FIRST + waiting.begun;
        waiting.begun += 1;
        waiting.by_number.insert(number, Waits { player, answer });
        number
    });
    happen(player, Event::Debug(number, command));
}

/// False: the command was the host's.
pub(super) fn replied(number: Number, status: &str, body: &str) -> bool {
    let waits = WAITING.with_borrow_mut(|waiting| waiting.by_number.remove(&number));
    if let Some(waits) = waits {
        let answer = Answer {
            status: status.to_owned().into(),
            ..Answer::ok(body)
        };
        // Whoever asked may have stopped waiting.
        _ = waits.answer.send(answer);
    }
    number >= FIRST
}

/// This visit answers nothing any more.
pub(super) fn over(player: u64) {
    WAITING.with_borrow_mut(|waiting| {
        waiting.by_number.retain(|_, waits| {
            let is_its = waits.player == player;
            if is_its {
                no_player(&waits.answer);
            }
            !is_its
        });
    });
}

fn no_player(answer: &Sender<Answer>) {
    _ = answer.send(Answer::conflict(NO_PIPELINE));
}
