//! What the player set in C# for every kind of film, recorded while the two could still be compared: settings and options in
//! their order, the log's lines, the engine's output and what is checked of the picture.

use serde_json::{Value, json};

use super::open;
use crate::formatting::test_files::file;

struct Recorded(Value);

impl Recorded {
    fn read() -> Self {
        let text = include_str!("../../../tests/fixtures/film-openings.json");
        Self(serde_json::from_str(text).expect("the recorded openings"))
    }

    fn cases(&self) -> &[Value] {
        self.0["cases"].as_array().expect("cases")
    }

    /// The lists hold each plan, decoder and situation once; a case has their numbers.
    fn question(&self, case: &Value) -> Value {
        let mut question = case["question"].clone();
        question["plan"] = self.item("plans", &question["plan"]);
        let situation = self.item("situations", &question["situation"]);
        for part in ["attempt", "display", "console"] {
            question[part] = situation[part].clone();
        }
        for claims in ["hardware_decode", "software_decode"] {
            let numbers = question["attempt"][claims].as_array().cloned();
            let decoders = numbers.expect("numbers of decoders");
            let decoders = decoders.iter().map(|number| self.item("decoders", number));
            question["attempt"][claims] = decoders.collect();
        }
        question
    }

    fn item(&self, list: &str, number: &Value) -> Value {
        let number = number.as_u64().expect("a number") as usize;
        self.0[list][number].clone()
    }
}

/// Without what is unset, as the answers are recorded.
pub(super) fn set_only(value: &Value) -> Value {
    match value {
        Value::Object(fields) => fields
            .iter()
            .map(|(name, value)| (name.clone(), set_only(value)))
            .filter(|(_, value)| ![json!(null), json!(false), json!([]), json!({})].contains(value))
            .collect(),
        Value::Array(items) => items.iter().map(set_only).collect(),
        other => other.clone(),
    }
}

#[test]
fn every_kind_of_film_opens_with_what_the_player_set() {
    let recorded = Recorded::read();
    assert!(recorded.cases().len() > 300);
    for case in recorded.cases() {
        let film = file(recorded.item("films", &case["film"]));
        let opening = open(recorded.question(case), &[film]);
        let answer = serde_json::to_value(&opening).expect("JSON");
        assert_eq!(set_only(&answer), case["answer"], "{}", case["name"]);
    }
}
