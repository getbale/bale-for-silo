use super::*;
use crate::home_layout::tests::{added, hidden, row, row_ids, with_config};

fn editor(rows: Vec<Row>) -> Editor {
    Editor::new(HomeLayout {
        rows,
        saved: Vec::new(),
    })
}

fn recipe(section_type: &str, config: Option<&str>) -> Source {
    Source::Recipe {
        section_type: section_type.to_owned(),
        config: super::super::config::canonical(config).unwrap(),
    }
}

fn collection(id: &str, is_own: bool) -> Source {
    let id = id.to_owned();
    Source::Collection { id, is_own }
}

fn of_type(row: Row, section_type: &str, title: &str) -> Row {
    Row {
        section_type: section_type.to_owned(),
        title: title.to_owned(),
        ..row
    }
}

#[test]
fn moves_stay_among_the_visible_rows_and_leave_hidden_ones_where_they_are() {
    let mut editor = editor(vec![
        row("a", 0),
        hidden(row("h", 1)),
        row("b", 2),
        row("c", 3),
    ]);
    assert!(!editor.step("a", -1));
    assert!(!editor.step("c", 1));
    assert!(!editor.step("h", 1));
    assert!(!editor.step("nope", 1));
    assert!(!editor.has_changes());
    assert!(editor.step("b", -1));
    assert_eq!(row_ids(editor.rows()), ["b", "h", "a", "c"]);
    let shown: Vec<_> = editor.shown().map(|row| row.id.as_str()).collect();
    assert_eq!(shown, ["b", "a", "c", "h"]);
    assert!(editor.has_changes());
}

#[test]
fn a_row_moved_to_an_end_leaves_hidden_ones_where_they_are() {
    let rows = || vec![row("a", 0), hidden(row("h", 1)), row("b", 2), row("c", 3)];
    let mut top = editor(rows());
    assert!(top.move_to_top("c"));
    assert_eq!(row_ids(top.rows()), ["c", "h", "a", "b"]);
    let is_hidden: Vec<_> = top.rows().iter().map(|row| row.hidden).collect();
    assert_eq!(is_hidden, [false, true, false, false]);
    let mut bottom = editor(rows());
    assert!(bottom.move_to_bottom("a"));
    assert_eq!(row_ids(bottom.rows()), ["b", "h", "c", "a"]);
}

#[test]
fn a_row_that_is_at_the_end_already_changes_nothing() {
    let mut editor = editor(vec![row("a", 0), hidden(row("h", 1)), row("b", 2)]);
    assert!(!editor.move_to_bottom("b"));
    assert!(!editor.move_to_top("a"));
    assert!(!editor.move_to_bottom("h"));
    assert!(!editor.move_to_top("nope"));
    assert_eq!(row_ids(editor.rows()), ["a", "h", "b"]);
    assert!(!editor.has_changes());
}

#[test]
fn a_hidden_row_moved_to_the_top_is_shown() {
    let mut editor = editor(vec![row("a", 0), row("b", 1), hidden(row("h", 2))]);
    assert!(editor.move_to_top("h"));
    assert_eq!(row_ids(editor.rows()), ["h", "a", "b"]);
    assert!(!editor.rows()[0].hidden);
}

#[test]
fn a_row_is_hidden_and_shown_in_its_place() {
    let mut editor = editor(vec![row("a", 0), row("b", 1)]);
    assert!(!editor.set_hidden("a", false));
    assert!(editor.set_hidden("a", true));
    assert_eq!(row_ids(editor.rows()), ["a", "b"]);
    assert!(editor.row("a").unwrap().hidden);
    assert!(editor.set_hidden("a", false));
    assert!(!editor.has_changes());
    assert!(!editor.set_hidden("nope", true));
}

#[test]
fn a_grabbed_row_goes_back_where_it_was() {
    let mut editor = editor(vec![row("a", 0), row("b", 1), row("c", 2)]);
    let before = editor.rows().to_vec();
    editor.step("c", -1);
    editor.step("c", -1);
    assert_eq!(row_ids(editor.rows()), ["c", "a", "b"]);
    editor.restore(before);
    assert_eq!(row_ids(editor.rows()), ["a", "b", "c"]);
    assert!(!editor.has_changes());
}

#[test]
fn a_recipe_is_there_only_with_the_same_config() {
    let movies = r#"{"media_type":"movie"}"#;
    let watchlist = of_type(row("w", 0), "watchlist", "Movies");
    let mut editor = editor(vec![with_config(watchlist, movies)]);
    assert!(!editor.has(&recipe("watchlist", None)));
    assert!(editor.has(&recipe("watchlist", Some(movies))));
    assert!(editor.has(&recipe("WATCHLIST", Some(movies))));
    assert!(!editor.has(&recipe("watchlist", Some(r#"{"media_type":"series"}"#))));
    editor.set_hidden("w", true);
    assert!(!editor.has(&recipe("watchlist", Some(movies))));
}

#[test]
fn lists_of_libraries_compare_as_sets() {
    let trending = of_type(row("t", 0), "trending_on_server", "Trending");
    let config = r#"{"filter_library_ids":[3,1,3],"window":"7d"}"#;
    let editor = editor(vec![with_config(trending, config)]);
    let same = r#"{"window":"7d","filter_library_ids":[1,3]}"#;
    assert!(editor.has(&recipe("trending_on_server", Some(same))));
}

#[test]
fn the_profiles_and_the_servers_collections_are_told_apart() {
    let mut editor = editor(vec![row("a", 0)]);
    let own = collection("col-9", true);
    assert_eq!(editor.add("Weekend", &own, "new-1".to_owned()), "new-1");
    let new = editor.row("new-1").unwrap();
    assert_eq!(new.section_type, "collection");
    assert_eq!(
        new.config.as_deref(),
        Some(r#"{"user_collection_id":"col-9"}"#)
    );
    assert!(editor.has(&own));
    assert!(!editor.has(&collection("col-9", false)));
    editor.add("Weekend", &collection("col-9", false), "new-2".to_owned());
    let new = editor.row("new-2").unwrap();
    assert_eq!(
        new.config.as_deref(),
        Some(r#"{"library_collection_id":"col-9"}"#)
    );
}

#[test]
fn only_a_row_of_the_profiles_own_is_deleted() {
    let mut editor = editor(vec![row("a", 0), added(row("mine", 1))]);
    assert!(!editor.delete("a"));
    assert!(!editor.delete("nope"));
    assert!(editor.delete("mine"));
    assert_eq!(row_ids(editor.rows()), ["a"]);
    assert!(editor.has_changes());
}

#[test]
fn adding_a_row_shows_the_hidden_one_like_it_or_appends_one() {
    let favorites = of_type(row("fav", 5), "favorites", "Favorites");
    let mut editor = editor(vec![row("a", 0), hidden(favorites)]);
    let shown = editor.add("favorites", &recipe("favorites", None), "new-1".to_owned());
    assert_eq!(shown, "fav");
    assert!(!editor.row("fav").unwrap().hidden);

    let gems = recipe("hidden_gems", Some("{}"));
    assert_eq!(
        editor.add("Hidden Gems", &gems, "new-1".to_owned()),
        "new-1"
    );
    let new = editor.rows().last().unwrap();
    assert!(new.is_custom && new.customized && !new.hidden && !new.featured);
    assert_eq!((new.position, new.item_limit), (6, 20));
    assert_eq!(new.config.as_deref(), Some("{}"));
    assert!(editor.has(&gems));
}

#[test]
fn a_hidden_row_that_was_changed_is_not_taken_for_a_new_one() {
    let favorites = || hidden(of_type(row("fav", 5), "favorites", "Favorites"));
    let other_limit = Row {
        item_limit: 30,
        ..favorites()
    };
    let featured = Row {
        featured: true,
        ..favorites()
    };
    let renamed = Row {
        title: "Loved".to_owned(),
        ..favorites()
    };
    for changed in [other_limit, featured, renamed] {
        let mut editor = editor(vec![changed]);
        let new = editor.add("Favorites", &recipe("favorites", None), "new-1".to_owned());
        assert_eq!(new, "new-1");
        assert!(editor.row("fav").unwrap().hidden);
    }
}

#[test]
fn new_ids_are_random_uuids() {
    let (id, other) = (new_id(), new_id());
    assert_ne!(id, other);
    let parts: Vec<usize> = id.split('-').map(str::len).collect();
    assert_eq!(parts, [8, 4, 4, 4, 12]);
    assert!(id.chars().all(|c| c == '-' || c.is_ascii_hexdigit()));
    assert_eq!(id.as_bytes()[14], b'4');
    assert!(matches!(id.as_bytes()[19], b'8' | b'9' | b'a' | b'b'));
}
