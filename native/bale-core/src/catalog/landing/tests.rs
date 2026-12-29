//! Where focus goes in a landing's rows, and what is read ahead. The samples agree with what the
//! app's first version made of the same rows.

use serde_json::{Value, json};

use super::*;
use crate::catalog::edits::Flags;
use crate::catalog::rows::{SectionsOptions, from_sections};
use crate::catalog::wire::{self, SectionCollection};
use crate::home_layout::RowPreview;

pub fn sections(answer: &str, options: Value) -> Landing {
    let options: SectionsOptions = serde_json::from_value(options).unwrap();
    let answer: SectionCollection = wire::read(answer.as_bytes()).unwrap();
    Landing::of_rows(from_sections(answer.sections.unwrap_or_default(), &options))
}

/// Home with these sections.
pub fn home(rows: Value) -> Landing {
    let options = json!({ "server": "https://silo.example" });
    sections(&json!({ "sections": rows }).to_string(), options)
}

/// A row without Explore all, of films with these ids.
fn row(id: &str, cards: &[&str]) -> Value {
    let cards: Vec<Value> = cards
        .iter()
        .map(|id| json!({ "content_id": id, "type": "movie" }))
        .collect();
    json!({ "id": id, "section_type": "recently_added", "featured": true, "items": cards })
}

fn with_explore_all(mut row: Value) -> Value {
    row["featured"] = json!(false);
    row
}

/// What the card menu's Play and "Remove from ..." go by.
#[test]
fn a_rows_type_says_whether_it_holds_progress() {
    for (section, continues, progress) in [
        ("continue_watching", true, true),
        ("IN_PROGRESS", true, true),
        ("next_up", false, true),
        ("custom_up_next", false, true),
        ("recently_added", false, false),
    ] {
        let landing = home(json!([{ "id": "r", "section_type": section, "items": [{}] }]));
        let row = &landing.rows[0];
        assert_eq!(row.is_continue_watching(), continues, "{section}");
        assert_eq!(row.is_progress(), progress, "{section}");
    }
}

fn target(section: &str, item: &str, row: i32, column: i32) -> Target {
    Target {
        section_id: section.to_owned(),
        item_id: item.to_owned(),
        section_index: row,
        item_index: column,
    }
}

fn focus(wanted: &Target, rows: Value) -> Option<(i32, i32)> {
    let found = home(rows).focus(wanted)?;
    Some((found.row, found.column))
}

fn at(row: i32, column: i32) -> Position {
    Position { row, column }
}

/// Android 45a869871: progress rows know an episode by its series, so a show that went on keeps focus even after it
/// moved to the front of the row.
#[test]
fn a_progress_card_follows_its_series_when_the_next_episode_replaces_it() {
    let episode = |id: &str, series: &str| json!({ "content_id": id, "type": "episode", "series_id": series });
    let watching = |items: [Value; 2]| json!([{ "id": "cw", "section_type": "continue_watching", "items": items }]);
    let before = home(watching([episode("a1", "a"), episode("b4", "b")]));
    let wanted = before.target(at(0, 1)).unwrap();
    assert_eq!(wanted.item_id, "\0series:b");
    let after = watching([episode("b5", "b"), episode("a1", "a")]);
    assert_eq!(focus(&wanted, after), Some((0, 0)));

    // Ordinary rows still know a card by its content.
    let recent = home(
        json!([{ "id": "recent", "section_type": "recently_added", "items": [
        episode("b4", "b"), { "content_id": "m1", "type": "movie" },
    ] }]),
    );
    let ids = [0, 1].map(|column| recent.target(at(0, column)).unwrap().item_id);
    assert_eq!(ids, ["b4", "m1"]);
}

#[test]
fn focus_follows_a_card_within_its_own_row() {
    let rows = json!([row("progress", &["m3"]), row("recent", &["m3", "m2", "m1"])]);
    assert_eq!(focus(&target("recent", "m3", 0, 2), rows), Some((1, 0)));
    // The title just played moved to the front.
    let rows = json!([row("cw", &["m8", "m1", "m2", "m3", "m4", "m5"])]);
    assert_eq!(focus(&target("cw", "m8", 0, 5), rows), Some((0, 0)));
}

#[test]
fn a_card_that_has_gone_leaves_focus_on_its_neighbour() {
    // Not on its copy in another row.
    let rows = json!([row("progress", &["m3"]), row("recent", &["m1", "m2"])]);
    assert_eq!(focus(&target("recent", "m3", 1, 2), rows), Some((1, 1)));
    // The row has gone: the nearest place, whatever title is there.
    let rows = json!([row("recent", &["m3", "m2", "m1"])]);
    assert_eq!(focus(&target("progress", "m3", 4, 2), rows), Some((0, 2)));
}

#[test]
fn a_row_without_cards_and_a_card_it_holds_twice_count_as_they_are_drawn() {
    let rows = json!([row("empty", &[]), row("recent", &["m1", "m1", "m2"])]);
    assert_eq!(focus(&target("recent", "m2", 0, 1), rows), Some((0, 2)));
}

#[test]
fn explore_all_stays_the_target_when_its_row_changes_length() {
    let cards = row("recent", &["m1", "m2", "m3"]);
    let explore = |column| target("recent", EXPLORE_ALL_KEY, 0, column);
    let longer = json!([with_explore_all(cards.clone())]);
    assert_eq!(focus(&explore(1), longer), Some((0, 3)));
    // Without it, the last card.
    assert_eq!(focus(&explore(3), json!([cards])), Some((0, 2)));
}

#[test]
fn no_rows_have_no_target() {
    assert_eq!(focus(&target("recent", "m1", 0, 0), json!([])), None);
}

#[test]
fn a_place_names_its_card_or_explore_all() {
    let shown = home(json!([
        row("a", &["a1", "a2"]),
        with_explore_all(row("b", &["b1", "b2", "b3"]))
    ]));
    let wanted = shown.target(at(1, 2)).unwrap();
    assert_eq!(wanted, target("b", "b3", 1, 2));
    // The row moved up and has a new card in front.
    let after = json!([row("b", &["b0", "b1", "b2", "b3"])]);
    assert_eq!(focus(&wanted, after), Some((0, 3)));
    assert_eq!(shown.target(at(1, 3)).unwrap().item_id, EXPLORE_ALL_KEY);
    assert_eq!(shown.target(at(0, 2)), None);
}

// ---- The samples

/// A row's id, whether it ends in Explore all, its count and its cards.
type Shown = (String, bool, u64, Vec<String>);

#[derive(Deserialize)]
struct Sample {
    answer: String,
    options: Value,
    rows: Vec<Shown>,
    av1: Option<Value>,
    places: Vec<Place>,
    edits: Vec<Edit>,
}

#[derive(Deserialize)]
struct Place {
    at: (i32, i32),
    target: Option<Target>,
    around: Vec<String>,
    /// What was remembered, and the place focus goes to.
    #[serde(default)]
    focus: Vec<(Target, Option<(i32, i32)>)>,
}

/// The flags of the title at a place, then its dismissal.
#[derive(Deserialize)]
struct Edit {
    at: (i32, i32),
    flags: Flags,
    /// What every card of the title shows then.
    cards: Vec<Value>,
    dismissed: Vec<Shown>,
    /// Pressed in the rows before the flags changed.
    dismissed_later: Vec<Shown>,
}

fn shown(rows: &[Row]) -> Vec<Shown> {
    let rows = rows.iter().map(|row| {
        let cards = row.cards.iter().map(|card| card.content_id.clone());
        (
            row.id.clone(),
            row.offers_explore_all(),
            RowPreview::of(row).count,
            cards.collect(),
        )
    });
    rows.collect()
}

fn facts(card: &Card) -> Value {
    let url = |address: Option<&Address>| address.map(|address| address.url().to_owned());
    let facts = card.facts();
    json!([
        card.in_watchlist,
        card.favorite,
        card.played,
        card.progress,
        card.position_seconds,
        facts["art"]["kind"],
        url(card.art.as_ref().map(|art| &art.address)),
        url(card.image.as_ref()),
        url(card.backdrop.as_ref()),
    ])
}

/// Numbers as doubles: the samples have a whole one without its fraction.
fn as_doubles(facts: &Value) -> Vec<Value> {
    let facts = facts.as_array().unwrap().iter();
    facts
        .map(|value| value.as_f64().map_or_else(|| value.clone(), Value::from))
        .collect()
}

#[test]
fn the_samples_have_the_same_focus_titles_and_edits() {
    let samples = include_str!("../../../tests/fixtures/landing-questions.json");
    let samples: Vec<Sample> = serde_json::from_str(samples).unwrap();
    assert!(samples.len() > 10);
    let (mut av1, mut dismissals) = (0, 0);
    for (number, sample) in samples.into_iter().enumerate() {
        let landing = sections(&sample.answer, sample.options);
        assert_eq!(shown(&landing.rows), sample.rows, "{number}");
        av1 += usize::from(sample.av1.is_some());
        let title = landing.av1_title().map(|title| json!(title));
        assert_eq!(title, sample.av1, "{number}");
        for place in sample.places {
            let (row, column) = place.at;
            let name = format!("{number}: {row}, {column}");
            assert_eq!(landing.target(at(row, column)), place.target, "{name}");
            assert_eq!(landing.around(at(row, column)), place.around, "{name}");
            for (wanted, expected) in place.focus {
                let found = landing
                    .focus(&wanted)
                    .map(|found| (found.row, found.column));
                assert_eq!(found, expected, "{name}: {wanted:?}");
            }
        }
        for edit in sample.edits {
            let place = at(edit.at.0, edit.at.1);
            let name = format!("{number}: {:?}", edit.flags);
            let edited = edits::flags(&landing.rows, &edit.flags);
            let cards = edited.iter().flat_map(|row| &row.cards);
            let cards = cards.filter(|card| card.content_id == edit.flags.content_id);
            let cards: Vec<_> = cards.map(|card| as_doubles(&facts(card))).collect();
            let expected: Vec<_> = edit.cards.iter().map(as_doubles).collect();
            assert_eq!(cards, expected, "{name}");
            let dismissed = edits::dismiss(&edited, &edited, place);
            assert_eq!(shown(&dismissed), edit.dismissed, "{name}");
            dismissals += usize::from(edit.dismissed != sample.rows);
            let later = edits::dismiss(&edited, &landing.rows, place);
            assert_eq!(shown(&later), edit.dismissed_later, "{name}");
        }
    }
    assert!(av1 > 3 && dismissals > 5, "{av1}, {dismissals}");
}
