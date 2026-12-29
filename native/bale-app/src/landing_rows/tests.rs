use bale_core::catalog::landing::Landing;
use bale_core::catalog::rows::{SectionsOptions, from_recommendations, from_sections};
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

// ---- The samples, which agree with what the app's first version made of the same rows

/// One landing and all that is drawn of it.
#[derive(serde::Deserialize)]
struct Sample {
    /// Home's or a library's answer with its options, or For You's.
    sections: Option<String>,
    options: Option<SectionsOptions>,
    discover: Option<String>,
    badges: Option<CardOverlayPreferencesData>,
    scale: f32,
    places: HashMap<String, SavedPlace>,
    drawn: Value,
}

#[derive(serde::Deserialize)]
struct SavedPlace {
    key: Option<String>,
    slot: usize,
}

impl Sample {
    fn landing(&self) -> Landing {
        if let Some(answer) = &self.discover {
            let options = json!({ "server": "https://silo.example:8443/base/" });
            let options = serde_json::from_value(options).unwrap();
            let answer = wire::read(answer.as_bytes()).unwrap();
            return Landing::of_rows(from_recommendations(answer, &options));
        }
        let answer = self.sections.as_ref().unwrap();
        let answer: SectionCollection = wire::read(answer.as_bytes()).unwrap();
        let sections = answer.sections.unwrap_or_default();
        Landing::of_rows(from_sections(sections, self.options.as_ref().unwrap()))
    }

    /// Without a card the first one is meant: a key that no card has.
    fn places(&self) -> HashMap<String, RowPlace> {
        let places = self.places.iter().map(|(row, place)| {
            let key = place.key.clone().unwrap_or("\0none".to_owned());
            let slot = place.slot;
            (row.clone(), RowPlace { key, slot })
        });
        places.collect()
    }
}

/// The numbers as the drawing holds them.
fn small(value: &Value) -> Value {
    value
        .as_f64()
        .map_or(Value::Null, |number| json!(number as f32))
}

fn style_sample(style: Option<&BadgeStyle>) -> Value {
    let Some(style) = style else {
        return Value::Null;
    };
    json!({
        "band": style.band, "flush_edges": style.flush_edges, "weight": style.weight,
        "font_size": style.font_size, "tracking": style.tracking, "height": style.height, "pad_x": style.pad_x,
        "pad_y": style.pad_y, "border": style.border, "radius": style.radius, "gap": style.gap, "inset": style.inset,
        "status_reserve": style.status_reserve, "scale": style.scale,
    })
}

fn assert_style(drawn: Option<&BadgeStyle>, sample: &Value, name: &str) {
    let mut sample = sample.clone();
    for (member, value) in sample.as_object_mut().into_iter().flatten() {
        if value.is_number() && member != "weight" {
            *value = small(value);
        }
    }
    assert_eq!(style_sample(drawn), sample, "{name}");
}

fn position_name(position: BadgePosition) -> &'static str {
    match position {
        BadgePosition::TopLeft => "top_left",
        BadgePosition::BottomLeft => "bottom_left",
        BadgePosition::BottomRight => "bottom_right",
        BadgePosition::LeftEdge => "left_edge",
        BadgePosition::RightEdge => "right_edge",
    }
}

/// Members that a sample leaves out are null here.
fn assert_card(card: &landing_content::Card, sample: &Value, name: &str) {
    assert_eq!(
        (json!(card.id), json!(card.name), json!(card.face.title)),
        (
            sample["id"].clone(),
            sample["name"].clone(),
            sample["title"].clone()
        ),
        "{name}"
    );
    assert_eq!(
        json!(card.face.progress),
        small(&sample["progress"]),
        "{name}"
    );
    assert_eq!(json!(card.face.watched), sample["watched"], "{name}");
    assert_eq!(
        json!(card.face.episodes_left),
        sample["episodes_left"],
        "{name}"
    );
    assert_eq!(card.explore, sample["explore"] == true, "{name}");
    let badges = card.face.badges.iter().map(|badge| {
        json!({ "position": position_name(badge.position), "text": badge.text, "fill": badge.fill,
            "ink": badge.ink, "edge": badge.edge })
    });
    assert_eq!(Value::Array(badges.collect()), sample["badges"], "{name}");
    let art = match &card.art {
        CardArt::None => json!([null, null]),
        CardArt::Gap { .. } => panic!("{name}: only an episode can be missing"),
        CardArt::Cover(key) => json!([key, null]),
        CardArt::Poster(key) => json!([null, { "kind": "poster", "key": key }]),
        CardArt::Title { logo, background } => match background {
            Some(under) => json!([null, { "kind": "title", "logo": logo, "background": under }]),
            None => json!([null, { "kind": "title", "logo": logo }]),
        },
    };
    assert_eq!(art, json!([sample["picture"], sample["art"]]), "{name}");

    let (hero, of) = (&card.hero, &sample["hero"]);
    let texts = [
        ("title", &hero.title),
        ("subtitle", &hero.subtitle),
        ("synopsis", &hero.synopsis),
        ("details", &hero.details),
        ("credit", &hero.credit),
        ("alert", &hero.alert),
    ];
    for (member, text) in texts {
        assert_eq!(
            text,
            of[member].as_str().unwrap_or_default(),
            "{name}: {member}"
        );
    }
    assert_eq!(json!(hero.logo), of["logo"], "{name}");
    assert_eq!(json!(hero.backdrop), of["backdrop"], "{name}");
    assert_eq!(json!(hero.metadata), of["metadata"], "{name}");
    let ratings = hero.ratings.iter().map(|rating| {
        json!({ "text": rating.text, "sample": rating.sample, "fill": rating.fill, "ink": rating.ink,
            "ink_to": rating.ink_to, "outline": rating.outline })
    });
    assert_eq!(Value::Array(ratings.collect()), of["ratings"], "{name}");
}

/// Every picture a card draws.
fn keys(card: &landing_content::Card) -> Vec<String> {
    let art = match &card.art {
        CardArt::None | CardArt::Gap { .. } => vec![],
        CardArt::Cover(key) | CardArt::Poster(key) => vec![key.clone()],
        CardArt::Title { logo, background } => logo.iter().chain(background).cloned().collect(),
    };
    let hero = card.hero.logo.iter().chain(&card.hero.backdrop).cloned();
    art.into_iter().chain(hero).collect()
}

#[test]
fn the_samples_are_drawn_the_same() {
    let samples = include_str!("../../tests/data/landing-drawn.json");
    let samples: Vec<Sample> = serde_json::from_str(samples).unwrap();
    assert!(samples.len() > 10);
    for (number, sample) in samples.iter().enumerate() {
        let landing = sample.landing();
        let places = sample.places();
        let (drawn, look) =
            drawn_rows(&landing.rows, sample.badges.as_ref(), &places, sample.scale);
        assert_style(
            look.as_ref(),
            &sample.drawn["badge_style"],
            &number.to_string(),
        );
        let rows = sample.drawn["rows"].as_array().unwrap();
        assert_eq!(drawn.len(), rows.len(), "{number}");
        for (index, (row, of)) in drawn.iter().zip(rows).enumerate() {
            let name = format!("{number}: row {index}");
            assert_eq!(row.title, of["title"], "{name}");
            assert_eq!(
                json!([row.column, row.slot]),
                json!([of["column"], of["slot"]]),
                "{name}"
            );
            assert_eq!(row.shape == Shape::Wide, of["shape"] == "wide", "{name}");
            assert_style(row.badges.as_ref(), &of["badge_style"], &name);
            let cards = of["cards"].as_array().unwrap();
            assert_eq!(row.cards.len(), cards.len(), "{name}");
            for (column, (card, of)) in row.cards.iter().zip(cards).enumerate() {
                assert_card(card, of, &format!("{name}, card {column}"));
                let keys = keys(card);
                // Every picture has its address.
                for (key, address) in keys.iter().zip(landing.pictures(&keys)) {
                    assert_eq!(address.map(|address| address.key()), Some(&**key), "{name}");
                }
            }
        }
    }
}

/// Every preset with accents from the server's values and the profile's, on poster and wide cards.
#[test]
fn every_preset_draws_the_same_badges() {
    /// Position, text, fill, ink and edge.
    type DrawnBadge = (String, String, u32, u32, u32);
    #[derive(serde::Deserialize)]
    struct Samples {
        answer: String,
        order: Vec<String>,
        styles: Vec<Value>,
        items: Vec<Value>,
        looks: Vec<Look>,
    }
    #[derive(serde::Deserialize)]
    struct Look {
        preset: String,
        style: usize,
        items: usize,
        /// The badges' look, on both kinds of cards.
        posters: Value,
        cards: Vec<Vec<DrawnBadge>>,
    }
    let samples = include_str!("../../tests/data/landing-badges.json");
    let samples: Samples = serde_json::from_str(samples).unwrap();
    assert_eq!(samples.looks.len(), 7 * 8 * 3);
    let answer: Value = serde_json::from_str(&samples.answer).unwrap();
    let landing = landing(answer["sections"].clone());
    for look in &samples.looks {
        let name = format!(
            "{}, style {}, items {}",
            look.preset, look.style, look.items
        );
        let settings = json!({
            "enabled": true, "source": "profile", "preset": look.preset, "style": samples.styles[look.style],
            "items": samples.items[look.items], "order": samples.order, "images": {},
        });
        let settings: CardOverlayPreferencesData = serde_json::from_value(settings).unwrap();
        let (drawn, posters) = drawn_rows(&landing.rows, Some(&settings), &HashMap::new(), 1.5);
        assert_style(posters.as_ref(), &look.posters, &name);
        assert_style(drawn[1].badges.as_ref(), &look.posters, &name);
        let cards = drawn.iter().flat_map(|row| &row.cards).map(|card| {
            let badges = card.face.badges.iter().map(|badge| {
                let position = position_name(badge.position).to_owned();
                (
                    position,
                    badge.text.clone(),
                    badge.fill,
                    badge.ink,
                    badge.edge,
                )
            });
            badges.collect::<Vec<_>>()
        });
        assert_eq!(cards.collect::<Vec<_>>(), look.cards, "{name}");
    }
}
