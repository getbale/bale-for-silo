//! The pages of cards: the landings, the grids and the lists, with what each card shows.

use super::*;
use crate::{grid_calls, landing_calls};

fn run(name: &str, with: &Value, api: Api, memory: &Memory) -> Outcome {
    let landing = |answer: landing_calls::LandingAnswer| {
        let page = answer.page.map(Page::Landing);
        (without_digests(json!(answer.facts)), page)
    };
    let grid = |answer: grid_calls::GridAnswer| {
        let page = answer.page.map(Page::Landing);
        (without_digests(json!(answer.facts)), page)
    };
    match name {
        "landing.home" => {
            let (contract, limit) = (&memory.settings_contract, &memory.item_limit);
            landing_calls::home(api, contract, limit, &read(with)).map(landing)
        }
        "landing.for_you" => landing_calls::for_you(api, &read(with)).map(landing),
        "grid.page" => grid_calls::page(api, &read(with)).map(grid),
        "library.collections" => grid_calls::collections(api, &read(with)).map(grid),
        name => panic!("no call {name}"),
    }
}

/// Bale only compares these with each other, and another version of Rust may make others.
fn without_digests(mut facts: Value) -> Value {
    let members = facts.as_object_mut().expect("facts");
    members.remove("digest");
    if let Some(next) = members.get_mut("next").and_then(Value::as_object_mut) {
        next.remove("query");
    }
    facts
}

#[test]
fn landings_are_read_as_recorded() {
    replay(
        include_str!("../../tests/fixtures/landing-answers.txt"),
        25,
        run,
    );
}

#[test]
fn grids_are_read_as_recorded() {
    replay(
        include_str!("../../tests/fixtures/grid-answers.txt"),
        60,
        run,
    );
}
