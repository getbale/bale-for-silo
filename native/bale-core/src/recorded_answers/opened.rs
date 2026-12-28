//! Pages that are opened from a server's text: rows of cards, and what a title says of its files, how one is started and what
//! a player shows of it.

use super::*;
use crate::catalog::title::Title;
use crate::formatting;
use crate::models::DecodeClaim;

/// Whether these claims admit one of a title's files, the first one if none is named.
fn decodes(with: &Value) -> bool {
    let text = with["text"].as_str().expect("the server's text");
    let title = Title::read(text.as_bytes(), "https://silo.example").expect("a title");
    let claims: Vec<DecodeClaim> = read(&with["claims"]);
    let file = title.version(with["file"].as_str());
    file.is_some_and(|file| formatting::decodes(file, &claims))
}

/// Opens the page `name`. A text that is none gives "nothing".
fn run(name: &str, with: &Value, _: Api, _: &Memory) -> Outcome {
    if name == "decodes" {
        return Ok((json!(decodes(with)), None));
    }
    let name = name.strip_prefix("open ").expect("a page to open");
    let text = with["text"].as_str().expect("the server's text");
    let options = with["options"].to_string();
    Ok(
        match Page::open(name, options.as_bytes(), text.as_bytes()) {
            Ok(page) => (Value::Null, Some(page)),
            Err(_) => (json!("nothing"), None),
        },
    )
}

#[test]
fn rows_of_cards_are_what_was_recorded() {
    let fixture = include_str!("../../tests/fixtures/landing-row-answers.txt");
    replay(fixture, 60, run);
}

#[test]
fn a_titles_files_are_told_as_recorded() {
    let fixture = include_str!("../../tests/fixtures/title-file-answers.txt");
    replay(fixture, 200, run);
}

#[test]
fn claims_admit_the_files_that_were_recorded() {
    let fixture = include_str!("../../tests/fixtures/title-decode-answers.txt");
    replay(fixture, 60, run);
}
