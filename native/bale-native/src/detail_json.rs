//! JSON of the title page's rows and events. Plain Rust, tested on Linux.

use serde_json::{Value, json};
use ui::card::Mark;
use ui::detail_event::{About, Subject};
use ui::detail_page::{GapWords, SeasonTab, Section, SectionCard, SectionShape};
use ui::detail_place::FocusPlace;

/// A section with its `cards`, which the caller reads. `None` without a title, and for a shape, a fact or a tab that
/// can't be shown.
pub fn section(json: &Value, cards: Vec<SectionCard>) -> Option<Section> {
    let text = |key: &str| json.get(key).and_then(Value::as_str);
    let index = |key: &str| json.get(key).and_then(Value::as_u64).map(|n| n as usize);
    let list = |key: &str| {
        let list = json.get(key).and_then(Value::as_array);
        list.map_or(&[][..], Vec::as_slice).iter()
    };
    let mut section = Section {
        kind: text("kind").map(str::to_owned),
        title: text("title")?.to_owned(),
        count: text("count").map(str::to_owned),
        shape: match text("shape") {
            Some("poster") | None => SectionShape::Poster,
            Some("wide") => SectionShape::Wide,
            Some("cast") => SectionShape::Cast,
            Some("facts") => SectionShape::Facts,
            Some(_) => return None,
        },
        cards,
        facts: list("facts").map(fact).collect::<Option<_>>()?,
        tabs: list("tabs").map(season_tab).collect::<Option<_>>()?,
        selected: index("selected").unwrap_or(0),
        remember: index("remember"),
        remember_slot: index("remember_slot"),
        skeletons: (
            index("skeletons_before").unwrap_or(0),
            index("skeletons_after").unwrap_or(0),
        ),
        awaited: false,
        empty: None,
    };
    // Once it has anything of its own to show, `loading` says nothing more.
    if flag(json, "loading") && !section.shown() && !section.has_placeholders() {
        (section.awaited, section.shape) = (true, SectionShape::Wide);
    }
    // The text of a picked season without episodes, in the place its cards and any skeleton cards would have.
    if section.cards.is_empty() && !section.tabs.is_empty() {
        section.empty = text("empty").map(str::to_owned);
        if section.empty.is_some() {
            section.skeletons = (0, 0);
        }
    }
    Some(section)
}

/// Where the JSON of a page puts focus: `{"action"}`, a button by its index in the same JSON's "actions", or
/// `{"section", "column"}`, a card. `None`: it stays.
pub fn focus(page: &Value) -> Option<FocusPlace> {
    let focus = page.get("focus")?;
    let index = |key: &str| Some(focus.get(key)?.as_u64()? as usize);
    let card = || {
        let (section, column) = (index("section")?, index("column")?);
        Some(FocusPlace::Card { section, column })
    };
    index("action").map(FocusPlace::Action).or_else(card)
}

fn flag(value: &Value, key: &str) -> bool {
    value.get(key).and_then(Value::as_bool) == Some(true)
}

/// A row of the Details facts: its label and value.
fn fact(fact: &Value) -> Option<(String, String)> {
    let text = |key: &str| Some(fact.get(key)?.as_str()?.to_owned());
    Some((text("label")?, text("value")?))
}

/// What `card` of the row `section` carries on its picture (ui-components.md "Watched mark", "Play sign"): every card of
/// a row with `play_sign` that sign, a watched episode (a card with a `season`) the check.
pub fn card_mark(section: &Value, card: &Value) -> Option<Mark> {
    if flag(section, "play_sign") {
        Some(Mark::Play)
    } else if card.get("season").is_some_and(Value::is_u64) && flag(card, "watched") {
        Some(Mark::Watched)
    } else {
        None
    }
}

/// What the host says for a card for episodes that aren't here: its words are drawn, not in its caption.
pub fn gap_name(card: &Value) -> Option<String> {
    let spoken = card.pointer("/gap/spoken")?;
    spoken.as_str().map(str::to_owned)
}

/// The words on a card for episodes that aren't here.
pub fn gap_words(gap: &Value) -> GapWords {
    let text = |key: &str| gap.get(key).and_then(Value::as_str).unwrap_or_default();
    GapWords {
        heading: text("heading").to_owned(),
        date: text("date").to_owned(),
        opens: flag(gap, "opens"),
    }
}

/// A season tab. A host that has no `accessible_count` means the count on the tab.
pub fn season_tab(tab: &Value) -> Option<SeasonTab> {
    let text = |key: &str| tab.get(key).and_then(Value::as_str);
    let count = text("count").unwrap_or_default();
    Some(SeasonTab {
        name: text("name")?.to_owned(),
        number: tab.get("number").and_then(Value::as_i64),
        count: count.to_owned(),
        accessible_count: text("accessible_count").unwrap_or(count).to_owned(),
        watched: tab.get("watched").and_then(Value::as_f64).unwrap_or(0.0) as f32,
    })
}

/// The text of an event about `subject` (the crate's documentation, "The Detail page").
pub fn event_text(subject: &Subject) -> String {
    let name = &subject.name;
    let about = match &subject.about {
        About::Card {
            row,
            item,
            column,
            slot,
        } => json!({"row": row, "item": item, "column": column, "slot": slot, "name": name}),
        About::Action(kind) => json!({"action": kind, "name": name}),
        About::Tab(number) => json!({"tab": number, "name": name}),
        About::Synopsis => json!({"synopsis": true, "name": name}),
        About::Nothing => json!({"name": name}),
    };
    about.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ui::detail::Detail;
    use ui::detail_rows::{model_section, rail_height};
    use ui::input::Action;
    use ui::layout::{Layout, XBOX};

    /// The C# side reads the same file (RustDetailSubjectTests).
    #[test]
    fn an_episode_that_is_not_here_has_its_words_and_says_them() {
        let gap =
            json!({"heading": "Missing", "date": "Aired Oct 4, 2024", "spoken": "2 Two, missing"});
        let words = GapWords {
            heading: "Missing".into(),
            date: "Aired Oct 4, 2024".into(),
            opens: false,
        };
        assert_eq!(gap_words(&gap), words);
        assert!(gap_words(&json!({"heading": "6 missing", "opens": true})).opens);
        assert_eq!(
            gap_name(&json!({"title": "2  Two", "gap": gap})).as_deref(),
            Some("2 Two, missing")
        );
        assert_eq!(gap_name(&json!({"title": "3  Three"})), None);
    }

    #[test]
    fn an_event_says_what_it_is_about() {
        let expected: Value =
            serde_json::from_str(include_str!("../tests/data/detail-events.json")).unwrap();
        let card = |row: Option<&str>, item: Option<&str>, column, slot| About::Card {
            row: row.map(str::to_owned),
            item: item.map(str::to_owned),
            column,
            slot,
        };
        let events = [
            (
                "card",
                card(Some("episodes"), Some("e7"), 6, 1),
                "Episode 7",
            ),
            ("facts", card(None, None, 0, 0), "Details"),
            ("action", About::Action("play"), "Resume"),
            ("tab", About::Tab(3), "Season 3, 8 episodes"),
            ("synopsis", About::Synopsis, "A text."),
            ("button", About::Nothing, "Retry"),
        ];
        assert_eq!(expected.as_object().unwrap().len(), events.len());
        for (event, about, name) in events {
            let subject = Subject {
                first: 0,
                second: 0,
                about,
                name: name.into(),
            };
            let text: Value = serde_json::from_str(&event_text(&subject)).unwrap();
            assert_eq!(text, expected[event], "{event}");
        }
    }

    #[test]
    fn an_id_with_a_control_character_survives_the_text() {
        // The Explore all card's id has one, so that no title's can equal it.
        let subject = Subject {
            first: 0,
            second: 0,
            about: About::Card {
                row: None,
                item: Some("\0all".into()),
                column: 0,
                slot: 0,
            },
            name: String::new(),
        };
        let text: Value = serde_json::from_str(&event_text(&subject)).unwrap();
        assert_eq!(text["item"], "\0all");
    }

    #[test]
    fn a_section_reads_every_member_and_needs_only_a_title() {
        let cards = vec![SectionCard::default(); 3];
        let episodes = json!({
            "kind": "episodes", "title": "Episodes", "count": "3", "shape": "wide",
            "tabs": [{"name": "Season 1"}, {"name": "Season 2"}], "selected": 1,
            "remember": 2, "remember_slot": 1, "skeletons_before": 4, "skeletons_after": 5,
        });
        let tab = |name: &str| SeasonTab {
            name: name.into(),
            ..SeasonTab::default()
        };
        assert_eq!(
            section(&episodes, cards.clone()),
            Some(Section {
                kind: Some("episodes".into()),
                title: "Episodes".into(),
                count: Some("3".into()),
                shape: SectionShape::Wide,
                cards,
                facts: Vec::new(),
                tabs: vec![tab("Season 1"), tab("Season 2")],
                selected: 1,
                remember: Some(2),
                remember_slot: Some(1),
                skeletons: (4, 5),
                awaited: false,
                empty: None,
            })
        );
        let bare = Section {
            title: "Related".into(),
            ..Section::default()
        };
        assert_eq!(
            section(&json!({"title": "Related"}), Vec::new()),
            Some(bare)
        );
        assert_eq!(section(&json!({"shape": "wide"}), Vec::new()), None);
    }

    #[test]
    fn a_loading_section_waits_for_its_episodes_until_it_has_something_to_show() {
        let read = |section_json: Value, cards: usize| {
            section(&section_json, vec![SectionCard::default(); cards]).unwrap()
        };
        let waiting = read(
            json!({"kind": "episodes", "title": "Episodes", "loading": true}),
            0,
        );
        // Its places are the episodes', whatever shape the host names.
        assert!(waiting.awaited);
        assert_eq!(waiting.shape, SectionShape::Wide);
        for (json, cards) in [
            (json!({"title": "t", "loading": false}), 0),
            (json!({"title": "t"}), 0),
            (json!({"title": "t", "loading": true}), 3),
            (
                json!({"title": "t", "loading": true, "tabs": [{"name": "Season 1"}]}),
                0,
            ),
            (
                json!({"title": "t", "loading": true, "skeletons_after": 8}),
                0,
            ),
        ] {
            let section = read(json, cards);
            assert!(!section.awaited);
            assert_eq!(section.shape, SectionShape::Poster);
        }
    }

    #[test]
    fn an_empty_season_says_so_and_down_goes_past_it() {
        let season = |more: Value, cards: usize| {
            let mut json = json!({"kind": "episodes", "title": "Episodes", "shape": "wide",
                "tabs": [{"name": "Season 1"}, {"name": "Season 2"}], "selected": 1, "empty": "No episodes available"});
            let members = more.as_object().unwrap().clone();
            json.as_object_mut().unwrap().extend(members);
            section(&json, vec![SectionCard::default(); cards]).unwrap()
        };
        let empty = season(json!({}), 0);
        assert_eq!(empty.empty.as_deref(), Some("No episodes available"));
        assert_eq!((empty.stops(), empty.awaited), (0, false));
        // The text is the season's own: no skeleton cards of a neighbour under it.
        let neighbour = season(json!({"skeletons_after": 8}), 0);
        assert_eq!(
            (neighbour.empty, neighbour.skeletons),
            (empty.empty.clone(), (0, 0))
        );
        // Episodes, or no tabs: no text.
        assert_eq!(season(json!({}), 3).empty, None);
        assert_eq!(season(json!({"tabs": []}), 0).empty, None);

        // The tabs take focus, the text doesn't.
        let layout = Layout::new(XBOX);
        let cast = section(
            &json!({"kind": "cast", "title": "Cast", "shape": "cast"}),
            vec![SectionCard::default(); 3],
        );
        let rows =
            [empty, cast.unwrap()].map(|s| model_section(&layout, &s, rail_height(&layout, &s)));
        let mut page = Detail::new(198.5, 242.0);
        page.set_actions(&["play"]);
        page.set_sections(&rows);
        page.press(Action::Down, false);
        assert_eq!(page.tab(), Some((0, 1)));
        page.press(Action::Down, false);
        assert_eq!(page.card(), Some((1, 0)));
        page.press(Action::Up, false);
        assert_eq!(page.tab(), Some((0, 1)));
    }

    #[test]
    fn a_page_puts_focus_on_a_card_or_a_button_or_leaves_it() {
        let read = |place: Value| focus(&json!({"hero": {}, "actions": [], "focus": place}));
        let (section, column) = (1, 4);
        assert_eq!(
            read(json!({"section": 1, "column": 4})),
            Some(FocusPlace::Card { section, column })
        );
        assert_eq!(read(json!({"action": 2})), Some(FocusPlace::Action(2)));
        for none in [
            json!(null),
            json!({}),
            json!({"section": 1}),
            json!({"section": -1, "column": -1}),
            json!({"action": -1}),
            json!({"action": "play"}),
            json!({"action": null}),
            json!("play"),
        ] {
            assert_eq!(read(none.clone()), None, "{none}");
        }
        assert_eq!(focus(&json!({"hero": {}})), None);
    }

    /// An older host leaves the newer members out; a newer one may send some that this version doesn't know.
    #[test]
    fn a_page_reads_the_same_without_new_members_and_with_unknown_ones() {
        let older = json!({"kind": "episodes", "title": "Episodes", "shape": "wide",
            "tabs": [{"name": "Season 1", "count": "8 episodes"}], "selected": 0, "remember": 1, "skeletons_after": 8});
        let read = |json: &Value| section(json, vec![SectionCard::default(); 2]).unwrap();
        let shown = read(&older);
        assert_eq!((shown.awaited, &shown.empty), (false, &None));
        assert_eq!(shown.tabs[0].number, None);
        assert_eq!(focus(&json!({"sections": [&older]})), None);

        let mut newer = older.clone();
        newer["later"] = json!({"section": 1, "action": 2});
        newer["tabs"][0]["later"] = json!(["Season 1"]);
        assert_eq!(read(&newer), shown);
        let page = json!({"later": 1, "sections": [newer], "focus": {"section": 0, "column": 1, "later": 5}});
        let (section, column) = (0, 1);
        assert_eq!(focus(&page), Some(FocusPlace::Card { section, column }));
    }

    #[test]
    fn a_section_with_a_shape_a_fact_or_a_tab_it_cannot_show_is_refused() {
        let read = |section_json: Value| section(&section_json, Vec::new());
        for (shape, read_as) in [
            ("poster", SectionShape::Poster),
            ("wide", SectionShape::Wide),
            ("cast", SectionShape::Cast),
            ("facts", SectionShape::Facts),
        ] {
            let section = read(json!({"title": "t", "shape": shape})).unwrap();
            assert_eq!(section.shape, read_as);
        }
        assert_eq!(read(json!({"title": "t", "shape": "circle"})), None);
        let facts = |facts: Value| read(json!({"title": "t", "shape": "facts", "facts": facts}));
        assert_eq!(
            facts(json!([{"label": "Director", "value": "A"}]))
                .unwrap()
                .facts,
            [("Director".to_owned(), "A".to_owned())]
        );
        assert_eq!(facts(json!([{"label": "Director"}])), None);
        assert_eq!(read(json!({"title": "t", "tabs": [{"count": "8"}]})), None);
    }

    #[test]
    fn a_watched_episode_gets_the_check_and_no_other_card_does() {
        let mark = |card: Value| card_mark(&json!({"shape": "wide", "cards": []}), &card);
        assert_eq!(
            mark(json!({"season": 0, "watched": true})),
            Some(Mark::Watched)
        );
        assert_eq!(mark(json!({"season": 0, "watched": false})), None);
        assert_eq!(mark(json!({"season": 3})), None);
        // No episode: a poster has its own corner, and a wide card elsewhere none.
        assert_eq!(mark(json!({"watched": true})), None);
    }

    #[test]
    fn a_season_tab_shows_the_short_count_and_names_the_whole_one() {
        let json = json!({"name": "Season 11", "count": "4 left", "accessible_count": "4 episodes left", "watched": 0.5});
        let tab = season_tab(&json).unwrap();
        assert_eq!((tab.count.as_str(), tab.watched), ("4 left", 0.5));
        assert_eq!(tab.accessible_name(), "Season 11, 4 episodes left");
        assert_eq!(tab.number, None);
        let numbered = season_tab(&json!({"name": "Specials", "number": 0})).unwrap();
        assert_eq!(numbered.number, Some(0));
        // An older host, and a season without a count.
        let old = season_tab(&json!({"name": "Season 1", "count": "4 left"})).unwrap();
        assert_eq!(old.accessible_name(), "Season 1, 4 left");
        assert_eq!(season_tab(&json!({"count": "4 left"})), None);
    }

    #[test]
    fn every_card_of_a_row_with_the_play_sign_gets_it() {
        let mark = |sign: Value| {
            let section = json!({"shape": "wide", "play_sign": sign});
            card_mark(&section, &json!({"id": "t", "picture": null}))
        };
        assert_eq!(mark(json!(true)), Some(Mark::Play));
        assert_eq!(mark(json!(false)), None);
        assert_eq!(mark(json!(null)), None);
    }
}
