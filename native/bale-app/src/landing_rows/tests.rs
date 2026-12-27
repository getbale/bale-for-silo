use bale_core::catalog::landing::Landing;
use bale_core::catalog::rows::{SectionsOptions, from_sections};
use bale_core::catalog::wire::{self, SectionCollection};
use serde_json::{Value, json};
use ui::card::BadgePosition;

use super::*;
use crate::cards::tests::preferences;

const SCALE: f32 = 2.0;

fn landing(sections: Value) -> Landing {
    let options = json!({
        "server": "https://media.example", "library_id": "7", "show_title_art": true,
        "episode_images": "show",
    });
    let options: SectionsOptions = serde_json::from_value(options).unwrap();
    let body = json!({ "sections": sections }).to_string();
    let sections: SectionCollection = wire::read(body.as_bytes()).unwrap();
    Landing::of_rows(from_sections(sections.sections.unwrap(), &options))
}

/// Continue Watching, whose cards are wide, a row of posters and one of collections.
fn rows() -> Landing {
    landing(json!([
        { "id": "cw", "title": "Continue Watching", "section_type": "continue_watching", "items": [
            { "content_id": "still", "type": "movie", "title": "Still", "backdrop_url": "https://a.example/still.jpg" },
            { "content_id": "logo", "type": "movie", "title": "Logo", "logo_url": "https://a.example/logo.png",
                "poster_url": "https://a.example/poster.jpg" },
            { "content_id": "poster", "type": "movie", "title": "Poster", "poster_url": "https://a.example/p2.jpg" },
        ] },
        { "id": "new", "title": "New", "section_type": "recently_added", "items": [
            { "content_id": "a", "type": "movie", "title": "A", "poster_url": "https://a.example/a.jpg",
                "overlay_summary": { "resolution": "2160p" } },
            { "content_id": "b", "type": "movie", "title": "B: Part Two", "overview": "Of B." },
        ] },
    ]))
}

fn ids(row: &landing_content::Row) -> Vec<&str> {
    row.cards.iter().map(|card| card.id.as_str()).collect()
}

#[test]
fn a_row_has_its_shape_its_cards_and_explore_all_at_its_end() {
    let (drawn, badges) = drawn_rows(&rows().rows, None, &HashMap::new(), SCALE);
    assert_eq!(badges, None);
    let [watching, new] = &drawn[..] else {
        panic!("{} rows", drawn.len());
    };
    assert_eq!(
        (watching.shape, &*watching.title),
        (Shape::Wide, "Continue Watching")
    );
    assert_eq!((new.shape, &*new.title), (Shape::Poster, "New"));
    assert_eq!(ids(new), ["a", "b", EXPLORE_ALL_KEY]);
    let explore = &new.cards[2];
    assert!(explore.explore && !new.cards[1].explore);
    assert_eq!(
        (&*explore.name, &explore.art),
        ("Explore all", &CardArt::None)
    );
    // The hero stays on the last title.
    assert_eq!(explore.hero, new.cards[1].hero);
    assert_eq!(explore.hero.subtitle, "PART TWO");
    assert_eq!(explore.hero.synopsis, "Of B.");
}

#[test]
fn a_wide_card_without_a_picture_shows_the_logo_or_the_whole_poster() {
    let (drawn, _) = drawn_rows(&rows().rows, None, &HashMap::new(), SCALE);
    let art = |column: usize| &drawn[0].cards[column].art;
    assert!(matches!(art(0), CardArt::Cover(key) if key.ends_with("still.jpg")));
    let CardArt::Title { logo, background } = art(1) else {
        panic!("{:?}", art(1));
    };
    assert!(logo.as_ref().unwrap().ends_with("logo.png"));
    assert!(background.as_ref().unwrap().ends_with("poster.jpg"));
    assert!(matches!(art(2), CardArt::Poster(key) if key.ends_with("p2.jpg")));
    assert!(matches!(&drawn[1].cards[0].art, CardArt::Cover(key) if key.ends_with("a.jpg")));
    assert_eq!(drawn[1].cards[1].art, CardArt::None);
}

#[test]
fn badges_are_as_large_on_a_wide_card_as_on_a_poster() {
    let badges = preferences();
    let (drawn, look) = drawn_rows(&rows().rows, Some(&badges), &HashMap::new(), SCALE);
    let look = look.expect("the posters' look");
    let wide = drawn[0].badges.expect("wide cards have their own");
    assert_eq!(wide, look);
    assert_eq!(drawn[1].badges, None);
    let [badge] = &drawn[1].cards[0].face.badges[..] else {
        panic!("{:?}", drawn[1].cards[0].face.badges);
    };
    assert_eq!(
        (badge.position, &*badge.text),
        (BadgePosition::TopLeft, "4K")
    );
    assert!(drawn[1].cards[1].face.badges.is_empty());
}

#[test]
fn every_row_is_on_the_card_it_was_left_on() {
    let landing = rows();
    let place = |key: &str, slot| RowPlace {
        key: key.to_owned(),
        slot,
    };
    let at = |row: &str, key: &str| {
        let places = HashMap::from([(row.to_owned(), place(key, 3))]);
        let (drawn, _) = drawn_rows(&landing.rows, None, &places, SCALE);
        [0, 1].map(|row| (drawn[row].column, drawn[row].slot))
    };
    assert_eq!(at("cw", "poster"), [(2, 3), (0, 0)]);
    assert_eq!(at("new", "b"), [(0, 0), (1, 3)]);
    assert_eq!(at("new", EXPLORE_ALL_KEY), [(0, 0), (2, 3)]);
    // It has gone: the first card.
    assert_eq!(at("new", "gone"), [(0, 0), (0, 3)]);
}
