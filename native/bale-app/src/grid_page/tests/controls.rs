//! The pills, the menus and the letters.

use super::*;

fn genres() -> Value {
    json!({ "genres": ["Action", "Drama"], "technical": { "resolutions": ["4K"] } })
}

impl Visit {
    /// The saved choices of the library, if they were saved since the last look.
    fn saved(&mut self) -> Option<Value> {
        let mut saved = None;
        self.asked.retain(|request| match request {
            Request::SaveFilter { filter } => {
                saved = Some(serde_json::to_value(filter).unwrap());
                false
            }
            _ => true,
        });
        saved
    }

    fn row(&self, title: &str) -> MenuRow {
        let rows = self.menu().expect("a menu is open").rows;
        rows.into_iter()
            .find(|row| row.title == title)
            .expect(title)
    }

    /// Chooses these values of one facet in the Filter menu, and closes it.
    fn filter(&mut self, facet: &str, values: &[&str]) {
        self.press("Filter");
        self.choose(facet);
        for value in values {
            self.choose(value);
        }
        self.told(Told::MenuBack);
        self.told(Told::MenuBack);
        assert_eq!(self.menu(), None);
    }
}

#[test]
fn another_sort_starts_the_list_again_with_focus_on_its_pill() {
    let mut visit = Visit::open(movies(), "ab|cd");
    visit.focus_card(1, 0);
    visit.press("Sort");
    let menu = visit.menu().unwrap();
    assert_eq!(menu.title.as_deref(), Some("Sort by"));
    assert!(!menu.drill_in);
    let chosen = &menu.rows[menu.focus];
    assert_eq!(
        (&*chosen.title, chosen.value.as_deref()),
        ("Date Added", Some("Newest"))
    );
    assert_eq!(menu.rows.iter().filter(|row| row.selected).count(), 1);
    assert!(
        menu.rows
            .iter()
            .all(|row| row.selected || row.value.is_none())
    );

    visit.choose("Title");
    assert_eq!(visit.menu(), None);
    assert_eq!(visit.titles(), "ab");
    assert!(
        visit.last_read().contains("sort=title"),
        "{}",
        visit.last_read()
    );
    assert_eq!(visit.pill(), Some("Sort · Title"));
    let control = &visit.screen.header.controls[0];
    assert_eq!(control.detail.as_deref(), Some("A–Z"));
    assert_eq!(control.name, "Sort · Title, A–Z");
    let saved = json!({ "sort": "title", "descending": false, "matchAll": true, "facets": {} });
    assert_eq!(visit.saved(), Some(saved));

    // The same one again turns it around.
    visit.press("Sort");
    assert_eq!(visit.row("Title").value.as_deref(), Some("A–Z"));
    visit.choose("Title");
    assert!(visit.last_read().contains("sort=-title"));
    assert_eq!(visit.saved().unwrap()["descending"], true);
}

#[test]
fn back_leaves_the_sort_as_it_is() {
    let mut visit = Visit::open(movies(), "ab");
    let reads = visit.reads().len();
    visit.press("Sort");
    visit.told(Told::MenuLeft);
    assert!(visit.menu().is_some());
    visit.told(Told::MenuBack);
    assert_eq!(visit.menu(), None);
    assert_eq!(visit.pill(), Some("Sort · Date Added"));
    // A late word about a menu that is gone does nothing.
    visit.told(Told::MenuChosen { row: 0 });
    visit.told(Told::MenuBack);
    assert_eq!(visit.reads().len(), reads);
    assert_eq!(visit.saved(), None);
}

#[test]
fn a_menu_that_cannot_open_gives_focus_back() {
    let mut visit = Visit::open(movies(), "ab");
    visit.press("Sort");
    visit.screen.focus = Focus::Nothing;
    visit.told(Told::MenuFailed);
    assert_eq!(visit.pill(), Some("Sort · Date Added"));
    visit.told(Told::MenuChosen { row: 0 });
    assert_eq!(visit.reads().len(), 1);
}

#[test]
fn the_filter_menu_counts_once_it_closes() {
    let mut visit = Visit::open(movies(), "ab");
    visit.library().facets = Some(genres());
    visit.press("Filter");
    let menu = visit.menu().unwrap();
    let titles: Vec<_> = menu.rows.iter().map(|row| row.title.as_str()).collect();
    // A facet the server has no values for is left out.
    assert_eq!(
        titles,
        [
            "Genre",
            "Decade",
            "Watch Status",
            "Resolution",
            "Dynamic Range",
            "All selected filters",
            "Any selected filter",
            "Preserve sort & filters",
            "Reset filters",
            "Done"
        ]
    );
    assert_eq!(
        (menu.title.as_deref(), menu.focus, menu.drill_in),
        (Some("Filters"), 0, false)
    );
    assert_eq!(
        visit.row("Preserve sort & filters").value.as_deref(),
        Some("On")
    );
    assert!(visit.row("Genre").drill_in && visit.row("All selected filters").selected);
    assert!(visit.row("Reset filters").muted);

    visit.choose("Genre");
    let menu = visit.menu().unwrap();
    let titles: Vec<_> = menu.rows.iter().map(|row| row.title.as_str()).collect();
    assert_eq!(titles, ["Action", "Drama", "Clear Genre"]);
    assert_eq!(
        (menu.title.as_deref(), menu.focus, menu.drill_in),
        (Some("Genre"), 0, true)
    );
    assert!(visit.row("Clear Genre").muted);
    visit.choose("Drama");
    assert!(visit.row("Drama").selected && !visit.row("Clear Genre").muted);
    // Nothing is read before the menu closes.
    assert_eq!(visit.reads().len(), 1);

    // Back to the facets, with focus on that one.
    visit.told(Told::MenuLeft);
    assert_eq!(visit.menu().unwrap().focus, 0);
    assert_eq!(visit.row("Genre").value.as_deref(), Some("Drama"));
    visit.choose("Watch Status");
    visit.choose("In Progress");
    visit.told(Told::MenuBack);
    assert_eq!(visit.menu().unwrap().focus, 2);
    assert_eq!(
        visit.row("Watch Status").value.as_deref(),
        Some("In Progress")
    );
    visit.choose("Any selected filter");
    visit.choose("Done");

    assert_eq!(visit.menu(), None);
    let body: Value = serde_json::from_str(&visit.last_read()).unwrap();
    assert_eq!(
        (&body["match"], &body["groups"].as_array().unwrap().len()),
        (&json!("any"), &2)
    );
    assert_eq!(visit.pill(), Some("Filter"));
    assert_eq!(
        visit.pills()[..3],
        ["Sort · Date Added", "Filter", "Clear filters"]
    );
    let control = &visit.screen.header.controls[1];
    assert_eq!(
        (control.badge.as_deref(), control.active),
        (Some("2"), true)
    );
    assert_eq!(control.name, "Filter, 2 active");
    let saved = json!({ "sort": "added_at", "descending": true, "matchAll": false,
        "facets": { "Genre": ["Drama"], "WatchStatus": ["in_progress"] } });
    assert_eq!(visit.saved(), Some(saved));
}

#[test]
fn a_filter_menu_that_changed_nothing_reads_nothing() {
    let mut visit = Visit::open(movies(), "ab");
    visit.library().facets = Some(genres());
    visit.filter("Genre", &["Drama", "Drama"]);
    assert_eq!(visit.reads().len(), 1);
    assert_eq!(visit.pill(), Some("Filter"));
}

#[test]
fn without_the_servers_values_the_fixed_ones_remain() {
    let mut visit = Visit::open(movies(), "ab");
    visit.press("Filter");
    let rows = visit.menu().unwrap().rows;
    let facets = rows.iter().filter(|row| row.drill_in);
    let facets: Vec<_> = facets.map(|row| row.title.as_str()).collect();
    assert_eq!(facets, ["Decade", "Watch Status", "Dynamic Range"]);
}

#[test]
fn the_filter_pill_asks_for_its_values_once() {
    let mut visit = Visit::open(movies(), "ab");
    visit.library().facets = Some(genres());
    visit.is_slow = true;
    visit.press("Filter");
    visit.press("Filter");
    assert_eq!(visit.waiting.len(), 1);
    // The page is left before they come.
    visit.step(Event::Close);
    visit.answer();
    assert_eq!(visit.menu(), None);
    visit.is_slow = false;
    visit.enter();
    visit.press("Filter");
    assert!(visit.menu().is_some());
}

#[test]
fn clear_filters_keeps_the_sort_and_puts_focus_on_filter() {
    let mut visit = Visit::open(movies(), "ab");
    visit.library().facets = Some(genres());
    visit.press("Sort");
    visit.choose("Title");
    visit.filter("Genre", &["Drama", "Action"]);
    assert_eq!(visit.screen.header.controls[1].badge.as_deref(), Some("1"));
    visit.press("Clear filters");
    assert_eq!(visit.pill(), Some("Filter"));
    assert_eq!(visit.pills(), ["Sort · Title", "Filter", "Jump to letter"]);
    assert!(visit.last_read().contains("sort=title"));
}

#[test]
fn reset_and_clear_work_in_place() {
    let mut visit = Visit::open(movies(), "ab");
    visit.library().facets = Some(genres());
    visit.press("Filter");
    visit.choose("Any selected filter");
    assert!(!visit.row("Reset filters").muted);
    visit.choose("Genre");
    visit.choose("Action");
    visit.choose("Drama");
    visit.choose("Clear Genre");
    assert!(!visit.row("Action").selected);
    visit.choose("Drama");
    visit.choose("Action");
    visit.told(Told::MenuLeft);
    assert_eq!(visit.row("Genre").value.as_deref(), Some("2 selected"));
    visit.choose("Reset filters");
    assert_eq!(visit.row("Genre").value.as_deref(), Some("Any"));
    assert!(visit.row("All selected filters").selected && visit.row("Reset filters").muted);
}

#[test]
fn a_library_keeps_its_choices_only_while_it_is_told_to() {
    let mut visit = Visit::open(movies(), "ab");
    visit.press("Filter");
    visit.choose("Preserve sort & filters");
    assert_eq!(
        visit.row("Preserve sort & filters").value.as_deref(),
        Some("Off")
    );
    let preserved = |visit: &Visit| match visit.asked.iter().rev().nth(1) {
        Some(Request::Preserve { on, filter }) => (*on, filter.sort.clone()),
        other => panic!("{other:?}"),
    };
    assert_eq!(preserved(&visit), (false, "added_at".to_owned()));
    visit.told(Told::MenuBack);
    visit.press("Sort");
    visit.choose("Year");
    assert_eq!(visit.saved(), None);
    visit.press("Filter");
    visit.choose("Preserve sort & filters");
    assert_eq!(preserved(&visit), (true, "year".to_owned()));
}

#[test]
fn kept_choices_are_there_from_the_start() {
    let kept = json!({ "sort": "title", "descending": true, "matchAll": true, "facets": { "Genre": ["Drama"] } });
    let start = Start {
        filter: Some(kept.to_string()),
        ..start(movies())
    };
    let mut visit = Visit::with(start, "ab", &mut SavedLists::default());
    visit.enter();
    let body: Value = serde_json::from_str(&visit.last_read()).unwrap();
    assert_eq!(
        (&body["sort"], &body["order"]),
        (&json!("title"), &json!("desc"))
    );
    assert_eq!(
        visit.pills()[..3],
        ["Sort · Title", "Filter", "Clear filters"]
    );
    assert_eq!(visit.saved(), None);
}

#[test]
fn a_letter_goes_with_the_sort_but_not_with_other_filters() {
    let letter = |entry, from_card| grid_content::Event::Letter { entry, from_card };
    let mut visit = Visit::open(movies(), "ab");
    let jump = Letters {
        jump: Some(2),
        chosen: 0,
    };
    assert_eq!(visit.letters(), Some(jump));
    // Opened from a card: focus goes to the first card there.
    visit.focus_card(1, 0);
    visit.drawn(letter(4, true));
    assert!(visit.last_read().contains("name_prefix=C"));
    assert_eq!(visit.letters(), Some(Letters { chosen: 4, ..jump }));
    assert_eq!(visit.screen.focus, Focus::Card(0));
    // Opened from the pill: it keeps focus.
    visit.drawn(letter(1, false));
    assert!(visit.last_read().contains("name_prefix=%23"));
    assert_eq!(visit.pill(), Some("Jump to letter"));
    visit.press("Sort");
    visit.choose("Title");
    assert!(visit.last_read().contains("name_prefix=%23"));
    // The letter is never kept.
    assert_eq!(visit.saved().unwrap().as_object().unwrap().len(), 4);
    visit.press("Filter");
    visit.choose("Done");
    assert!(!visit.last_read().contains("name_prefix"));
    assert_eq!(visit.letters(), Some(jump));
}

#[test]
fn a_pill_change_during_another_one_counts_alone() {
    let mut visit = Visit::open(movies(), "ab|cd");
    visit.is_slow = true;
    visit.press("Sort");
    visit.choose("Title");
    visit.press("Sort");
    visit.choose("Year");
    assert_eq!(visit.waiting.len(), 2);
    visit.answer();
    assert_eq!(visit.titles(), "ab");
    assert_eq!(visit.screen.state, State::Loading);
    visit.answer();
    assert_eq!(visit.screen.state, State::Content);
    assert_eq!(visit.pill(), Some("Sort · Year"));
}

#[test]
fn inline_favorites_show_one_kind_and_share_sort_and_filter_with_the_page() {
    let mut saved = SavedLists::default();
    let mut inline = Visit::with(start(inline_favorites()), "ab", &mut saved);
    inline.library().total = Some(2);
    inline.enter();
    assert_eq!(
        inline.pills(),
        ["Movies", "TV Shows", "Sort · Recently Saved", "Filter"]
    );
    assert!(inline.screen.header.controls[0].active && inline.last_read().contains("type=movie"));
    assert_eq!(inline.count(), Some("2 items"));
    let reads = inline.reads().len();
    inline.press("Movies");
    assert_eq!(inline.reads().len(), reads);
    inline.press("TV Shows");
    assert!(inline.screen.header.controls[1].active && inline.last_read().contains("type=series"));
    assert_eq!(inline.pill(), Some("TV Shows"));
    inline.press("Sort");
    inline.choose("Year");
    // A saved list's choices are kept by nothing but the running app.
    assert_eq!(inline.saved(), None);

    let mut page = Visit::with(start(favorites()), "ab", &mut saved);
    page.enter();
    assert_eq!(page.pills(), ["Sort · Year", "Filter"]);
    assert!(page.last_read().contains("sort=-year") && !page.last_read().contains("type="));
    page.press("Sort");
    page.choose("Recently Saved");
    assert_eq!(
        page.screen.header.controls[0].detail.as_deref(),
        Some("Default")
    );

    // The inline one has it on its return, and still its own kind.
    inline.come_back();
    assert_eq!(inline.pills()[2], "Sort · Recently Saved");
    assert!(inline.last_read().contains("type=series") && !inline.last_read().contains("sort="));

    let mut watchlist = Visit::with(
        start(json!({ "kind": "personal", "list": "watchlist" })),
        "ab",
        &mut saved,
    );
    watchlist.enter();
    watchlist.press("Sort");
    watchlist.choose("Title");
    let mut again = Visit::with(start(favorites()), "ab", &mut saved);
    again.enter();
    assert_eq!(again.pills()[0], "Sort · Recently Saved");

    // Another viewer starts anew.
    let someone = Start {
        viewer: "someone".to_owned(),
        ..start(json!({ "kind": "personal", "list": "watchlist" }))
    };
    let mut other = Visit::with(someone, "ab", &mut saved);
    other.enter();
    assert_eq!(other.pills()[0], "Sort · Recently Saved");
}

#[test]
fn a_collections_list_of_titles_keeps_its_own_order_first() {
    let mut visit = Visit::open(collection(), "ab");
    assert!(!visit.last_read().contains("sort="));
    assert_eq!(visit.pills(), ["Sort · Collection Order", "Filter"]);
    assert_eq!(visit.letters(), None);
    visit.library().facets = Some(genres());
    visit.press("Filter");
    assert!(
        visit
            .menu()
            .unwrap()
            .rows
            .iter()
            .all(|row| row.title != "Preserve sort & filters")
    );
    visit.told(Told::MenuBack);
    visit.press("Sort");
    visit.choose("Collection Order");
    assert_eq!(visit.reads().len(), 1);
    visit.press("Sort");
    visit.choose("Title");
    assert_eq!(visit.saved(), None);
}
