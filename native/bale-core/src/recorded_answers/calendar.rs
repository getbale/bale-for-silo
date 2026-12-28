//! The Calendar: a month's releases, as every region writes them, and the art of their cards.

use super::*;
use crate::calendar_calls;

fn run(name: &str, with: &Value, api: Api, memory: &Memory) -> Outcome {
    let (contract, art) = (&memory.settings_contract, &memory.calendar_art);
    match name {
        "calendar.month" => {
            let (facts, month) = calendar_calls::month(api, contract, art, &read(with))?;
            Ok((json!(facts), Some(Page::Calendar(month))))
        }
        "calendar.art" => written(calendar_calls::art(api, art, &read(with))),
        name => panic!("no call {name}"),
    }
}

#[test]
fn months_are_read_as_recorded() {
    replay(
        include_str!("../../tests/fixtures/calendar-month-answers.txt"),
        20,
        run,
    );
}

#[test]
fn the_art_of_releases_is_chosen_as_recorded() {
    replay(
        include_str!("../../tests/fixtures/calendar-art-answers.txt"),
        15,
        run,
    );
}
