use bale_core::catalog::episodes::Tab;
use bale_core::catalog::grid_json;
use bale_core::catalog::hero;
use bale_core::catalog::title::credits::DetailFact;

use super::*;

fn row(kind: SectionKind, shape: &'static str) -> title_json::Section<'static> {
    title_json::Section {
        kind,
        title: "Row",
        count: None,
        shape,
        play_sign: false,
        cards: Vec::new(),
        facts: None,
        tabs: Vec::new(),
        selected: None,
        remember: None,
        remember_slot: None,
        skeletons_before: 0,
        skeletons_after: 0,
        loading: false,
        empty: None,
    }
}

fn face(id: &'static str, picture: Option<&'static str>) -> title_json::SectionCard<'static> {
    title_json::SectionCard {
        face: grid_json::Face::plain(id, "Part 1", picture),
        role: None,
        season: None,
        explore: false,
        title_art: None,
        gap: None,
    }
}

fn gap() -> GapFace<'static> {
    GapFace {
        heading: "Missing".to_owned(),
        date: "Aired Oct 4, 2024".to_owned(),
        spoken: "3. Part 3, missing".to_owned(),
        still: None,
        background: None,
        missing: false,
        opens: false,
    }
}

fn season_tab() -> Tab {
    Tab {
        name: "Season 11".to_owned(),
        count: "4 left".to_owned(),
        watched: 0.5,
        accessible_count: "4 episodes left".to_owned(),
    }
}

/// A season's row with tabs.
fn season(tab: &Tab) -> title_json::Section<'_> {
    title_json::Section {
        tabs: vec![title_json::SeasonTab { tab, number: 11 }],
        ..row(SectionKind::Episodes, "wide")
    }
}

#[test]
fn a_row_has_everything_that_is_said_of_it() {
    let tab = season_tab();
    let drawn = section(title_json::Section {
        count: Some("3".to_owned()),
        cards: vec![face("1-1", None)],
        selected: Some(1),
        remember: Some(2),
        remember_slot: Some(1),
        skeletons_before: 4,
        skeletons_after: 5,
        ..season(&tab)
    });
    assert_eq!(drawn.kind.as_deref(), Some("episodes"));
    assert_eq!(
        (drawn.title.as_str(), drawn.count.as_deref()),
        ("Row", Some("3"))
    );
    assert_eq!((drawn.shape, drawn.selected), (SectionShape::Wide, 1));
    let places = (drawn.remember, drawn.remember_slot, drawn.skeletons);
    assert_eq!(places, (Some(2), Some(1), (4, 5)));
    assert_eq!(
        (drawn.cards.len(), drawn.awaited, drawn.empty),
        (1, false, None)
    );
    let expected = SeasonTab {
        name: "Season 11".to_owned(),
        number: Some(11),
        count: "4 left".to_owned(),
        accessible_count: "4 episodes left".to_owned(),
        watched: 0.5,
    };
    assert_eq!(drawn.tabs, [expected]);
    assert_eq!(
        drawn.tabs[0].accessible_name(),
        "Season 11, 4 episodes left"
    );
}

#[test]
fn every_row_has_a_name_and_a_shape() {
    use SectionKind::{Cast, Collections, Details, Episodes, Related, Trailers};
    for (kind, name, shape, drawn_as) in [
        (Episodes, "episodes", "wide", SectionShape::Wide),
        (Cast, "cast", "cast", SectionShape::Cast),
        (Trailers, "trailers", "wide", SectionShape::Wide),
        (Collections, "collections", "poster", SectionShape::Poster),
        (Related, "related", "poster", SectionShape::Poster),
        (Details, "details", "facts", SectionShape::Facts),
    ] {
        let drawn = section(row(kind, shape));
        assert_eq!((drawn.kind.as_deref(), drawn.shape), (Some(name), drawn_as));
        assert_eq!(row_named(name), Some(kind));
        // bale-core names it so to the debug server too.
        assert_eq!(serde_json::to_value(kind).unwrap(), name);
    }
    assert_eq!(row_named("other"), None);
}

#[test]
fn a_loading_row_waits_for_its_episodes_until_it_has_something_to_show() {
    let tab = season_tab();
    let waiting = |section| title_json::Section {
        loading: true,
        ..section
    };
    // Its places are the episodes', whatever its shape.
    let alone = section(waiting(row(SectionKind::Episodes, "poster")));
    assert_eq!((alone.awaited, alone.shape), (true, SectionShape::Wide));
    let with_card = title_json::Section {
        cards: vec![face("1-1", None)],
        ..row(SectionKind::Episodes, "wide")
    };
    let with_skeletons = title_json::Section {
        skeletons_after: 8,
        ..row(SectionKind::Episodes, "wide")
    };
    for shown in [with_card, with_skeletons, season(&tab)] {
        assert!(!section(waiting(shown)).awaited);
    }
    assert!(!section(row(SectionKind::Episodes, "wide")).awaited);
}

#[test]
fn an_empty_season_says_so_in_the_place_of_its_cards() {
    let tab = season_tab();
    let empty = || title_json::Section {
        empty: Some("No episodes available"),
        // Those of a neighbour, which would lie under the text.
        skeletons_after: 8,
        ..season(&tab)
    };
    let drawn = section(empty());
    assert_eq!(drawn.empty.as_deref(), Some("No episodes available"));
    assert_eq!((drawn.skeletons, drawn.stops()), ((0, 0), 0));
    // Episodes, or no tabs: no text.
    let with_card = title_json::Section {
        cards: vec![face("1-1", None)],
        ..empty()
    };
    let without_tabs = title_json::Section {
        tabs: Vec::new(),
        ..empty()
    };
    for other in [with_card, without_tabs] {
        let drawn = section(other);
        assert_eq!((drawn.empty, drawn.skeletons), (None, (0, 8)));
    }
}

#[test]
fn a_watched_episode_has_the_check_and_every_card_of_a_play_row_the_sign() {
    let watched = |season| {
        let mut watched = face("1-1", None);
        (watched.face.watched, watched.season) = (true, season);
        watched
    };
    assert_eq!(card(watched(Some(0)), false).face.mark, Some(Mark::Watched));
    // No episode: a poster has its own corner.
    let poster = card(watched(None), false).face;
    assert_eq!((poster.mark, poster.watched), (None, true));
    let mut unwatched = watched(Some(0));
    unwatched.face.watched = false;
    assert_eq!(card(unwatched, false).face.mark, None);
    assert_eq!(card(face("t", None), true).face.mark, Some(Mark::Play));
    let trailers = section(title_json::Section {
        play_sign: true,
        cards: vec![face("t", None)],
        ..row(SectionKind::Trailers, "wide")
    });
    assert_eq!(trailers.cards[0].face.mark, Some(Mark::Play));
}

#[test]
fn an_episode_that_is_not_here_has_its_words_and_says_them() {
    let missing = title_json::SectionCard {
        gap: Some(GapFace {
            background: Some("wide"),
            missing: true,
            ..gap()
        }),
        season: Some(1),
        ..face("2-3", None)
    };
    let drawn = card(missing, false);
    assert_eq!(drawn.name, "3. Part 3, missing");
    assert_eq!(drawn.face.title, "Part 1");
    let words = GapWords {
        heading: "Missing".to_owned(),
        date: "Aired Oct 4, 2024".to_owned(),
        opens: false,
    };
    assert_eq!((drawn.gap, drawn.season), (Some(words), Some(1)));
    let art = |key: &str, is_still, is_gray| CardArt::Gap {
        key: key.to_owned(),
        is_still,
        is_gray,
    };
    assert_eq!(drawn.art, art("wide", false, true));
    // Its own still counts before the art of its series.
    let still = GapFace {
        still: Some("still"),
        background: Some("wide"),
        ..gap()
    };
    assert_eq!(gap_art(&still), art("still", true, false));
    assert_eq!(gap_art(&gap()), CardArt::None);
}

#[test]
fn an_episode_without_a_picture_has_its_series_art() {
    let art = |picture, logo, background| {
        let title_art = Some(TitleArt { logo, background });
        let card = title_json::SectionCard {
            title_art,
            ..face("1-1", picture)
        };
        super::card(card, false).art
    };
    let title = |logo: Option<&str>, background: Option<&str>| CardArt::Title {
        logo: logo.map(str::to_owned),
        background: background.map(str::to_owned),
    };
    assert_eq!(
        art(None, "logo", Some("wide")),
        title(Some("logo"), Some("wide"))
    );
    assert_eq!(art(None, "logo", None), title(Some("logo"), None));
    // An empty logo is none: the background alone.
    assert_eq!(art(None, "", Some("wide")), title(None, Some("wide")));
    let cover = CardArt::Cover("still".to_owned());
    assert_eq!(art(Some("still"), "logo", None), cover);
    assert_eq!(card(face("1-1", None), false).art, CardArt::None);
}

#[test]
fn a_card_keeps_its_role_its_place_and_its_look() {
    let drawn = card(
        title_json::SectionCard {
            role: Some("Captain"),
            explore: true,
            ..face("7", Some("photo"))
        },
        false,
    );
    assert_eq!((drawn.id.as_str(), drawn.role.as_str()), ("7", "Captain"));
    assert_eq!((drawn.explore, drawn.name.as_str()), (true, "Part 1"));
}

#[test]
fn the_details_are_labels_and_values() {
    let facts = [DetailFact {
        label: "Director",
        value: "Ann Lee".to_owned(),
    }];
    let drawn = section(title_json::Section {
        facts: Some(&facts),
        ..row(SectionKind::Details, "facts")
    });
    let expected = [("Director".to_owned(), "Ann Lee".to_owned())];
    assert_eq!(drawn.facts, expected);
}

#[test]
fn every_button_has_its_kind() {
    let action = |kind, on| Action {
        kind,
        label: "Label".to_owned(),
        detail: Some("12 min left".to_owned()),
        progress: Some(0.5),
        on,
    };
    for (kind, on, drawn_as) in [
        ("play", false, ActionKind::Play),
        ("restart", false, ActionKind::Restart),
        ("trailer", false, ActionKind::Trailer),
        ("watchlist", false, ActionKind::Watchlist { on: false }),
        ("watchlist", true, ActionKind::Watchlist { on: true }),
        ("more", false, ActionKind::More),
        ("coming-soon", false, ActionKind::ComingSoon),
    ] {
        let drawn = button(action(kind, on));
        assert_eq!(drawn.kind, drawn_as);
        // The page is told a press by the same name.
        assert_eq!(drawn.kind.name(), kind);
        let texts = (drawn.label.as_str(), drawn.detail.as_deref());
        assert_eq!(texts, ("Label", Some("12 min left")));
        assert_eq!(drawn.progress, Some(0.5));
    }
}

#[test]
fn a_drawing_of_the_top_sends_focus_to_a_button_alone() {
    let drawing = |focus| TitleJson {
        badge_style: None,
        hero: hero::Hero::titled("Harbor"),
        actions: Vec::new(),
        sections: Vec::new(),
        focus,
    };
    let card = Place::Card {
        section: 1,
        column: 4,
    };
    let action = Place::Action { action: 2 };
    for (place, of_page, of_top) in [
        (Some(action), Some(FocusPlace::Action(2)), Some(2)),
        (
            Some(card),
            Some(FocusPlace::Card {
                section: 1,
                column: 4,
            }),
            None,
        ),
        (None, None, None),
    ] {
        let Draw::Page { page, focus } = page(drawing(place)) else {
            panic!("the whole page");
        };
        assert_eq!((page.hero.title.as_str(), focus), ("HARBOR", of_page));
        let Draw::Top { hero, focus, .. } = top(drawing(place)) else {
            panic!("the top");
        };
        assert_eq!((hero.title.as_str(), focus), ("HARBOR", of_top));
    }
}

#[test]
fn a_page_loads_in_the_shape_it_will_have() {
    assert_eq!(shape(Loading::Series), LoadingShape::Series);
    assert_eq!(shape(Loading::Movie), LoadingShape::Movie);
    assert_eq!(shape(Loading::None), LoadingShape::Nothing);
}
