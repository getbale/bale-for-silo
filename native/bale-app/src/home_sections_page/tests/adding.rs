//! What Add row offers.

use super::*;

fn with_choices() -> Library {
    let recipe = |kind: &str, title: &str, text: &str| json!({ "type": kind, "presets": [{ "key": kind, "display_name": title, "description_short": text }] });
    Library {
        recipes: json!({ "categories": [
            { "category": "popular", "recipes": [recipe("most_watched", "Most Watched", "All-time favorites.")] },
            { "category": "whats_new", "recipes": [recipe("recently_added", "Recently Added", "The newest.")] }] }),
        collections: vec![
            json!({ "id": "u1", "name": "Weekend", "item_count": 1200 }),
            json!({ "id": "u2", "name": "Empty" }),
        ],
        library_collections: vec![json!({ "id": "c1", "title": "Sagas" })],
        ..Library::new()
    }
}

fn said(row: &MenuRow) -> (&str, &str) {
    (&row.title, row.value.as_deref().unwrap_or("-"))
}

#[test]
fn the_choices_are_the_recipes_and_the_collections_under_headings() {
    let mut visit = Visit::open(with_choices());
    visit.is_slow = true;
    visit.press("Add row");
    assert_eq!(visit.hint(), "Loading rows you can add…");
    assert_eq!(visit.screen.content.mode, Drawn::Busy);
    visit.key(Action::Back);
    assert!(!visit.has_left());
    visit.answer();
    let menu = visit.menu().unwrap();
    assert_eq!(menu.title.as_deref(), Some("Add row"));
    assert_eq!(
        (menu.beside_rows, menu.closes_on_left),
        (Some(162.5), false)
    );
    let rows: Vec<_> = menu.rows.iter().map(said).collect();
    let expected = [
        ("What's New", "-"),
        ("Recently Added", "Added"),
        ("Popular", "-"),
        ("Most Watched", "All-time favorites."),
        ("Your Collections", "-"),
        ("Weekend", "1,200 titles"),
        ("Empty", ""),
        ("Server Collections", "-"),
        ("Sagas", "Films"),
    ];
    assert_eq!(rows, expected);
    let headings: Vec<_> = menu.rows.iter().map(|row| row.heading).collect();
    let no_value: Vec<_> = expected.iter().map(|(_, value)| *value == "-").collect();
    assert_eq!(headings, no_value);
    let muted = menu.rows.iter().filter(|row| row.muted);
    assert_eq!(muted.map(said).collect::<Vec<_>>(), [expected[1]]);
    // What is on the page already can't be chosen.
    visit.choose("Recently Added");
    visit.choose("Popular");
    assert_eq!(visit.menu(), Some(menu));
    visit.told(Told::MenuBack);
    assert_eq!(visit.screen.focus_name(), "Add row");
}

#[test]
fn a_new_row_comes_last_with_focus_on_it() {
    let mut visit = Visit::open(with_choices());
    visit.press("Add row");
    visit.choose("Most Watched");
    let rows = ["Movies", "Series", "Anime", "Mine", "Most Watched", "Moods"];
    assert_eq!(visit.screen.rows(), rows);
    assert_eq!(visit.screen.focus_name(), "Most Watched, Yours");
    for collection in ["Weekend", "Sagas"] {
        visit.press("Add row");
        visit.choose(collection);
    }
    visit.press("Add row");
    let menu = visit.menu().unwrap();
    for added in ["Most Watched", "Weekend", "Sagas"] {
        let row = menu.rows.iter().find(|row| row.title == added).unwrap();
        assert_eq!((row.value.as_deref(), row.muted), (Some("Added"), true));
    }
    visit.told(Told::MenuBack);
    visit.key(Action::Back);
    let saves = visit.saves();
    // After those of the hidden row and of the profile's first own one.
    let new = &saves[0]["overrides"].as_array().unwrap()[2..];
    let saved = |field: &str| -> Vec<&Value> { new.iter().map(|entry| &entry[field]).collect() };
    let types = ["most_watched", "collection", "collection"];
    assert_eq!(saved("user_section_type"), types);
    assert_eq!(saved("user_title"), ["Most Watched", "Weekend", "Sagas"]);
    assert_eq!(saved("position"), [5, 6, 7]);
    let configs = [
        Value::Null,
        json!({ "user_collection_id": "u1" }),
        json!({ "library_collection_id": "c1" }),
    ];
    assert_eq!(saved("user_config"), configs.iter().collect::<Vec<_>>());
}

/// A server without any of the lists still has the rows that every server has.
#[test]
fn without_an_answer_the_usual_rows_are_offered() {
    let mut visit = Visit::open(with_choices());
    visit.is_slow = true;
    visit.press("Add row");
    visit.fail(ApiError::Unreadable);
    let menu = visit.menu().unwrap();
    let headings = menu.rows.iter().filter(|row| row.heading);
    let headings: Vec<_> = headings.map(|row| row.title.as_str()).collect();
    assert_eq!(
        headings,
        ["Keep Watching", "What's New", "Popular", "For You"]
    );
    assert_eq!(menu.rows.len() - headings.len(), 9);
}
