//! Invented titles for the Home page, until it has real ones: the test app and Bale's debug page both show them.

use std::path::Path;

use super::home::{Card, Content, Row, Shape, Tab};
use crate::icon::Icon;

const ROWS: [(&str, Shape); 6] = [
    ("Continue Watching", Shape::Wide),
    ("Recently Added Movies", Shape::Poster),
    ("Recently Added Shows", Shape::Poster),
    ("Because It Rained", Shape::Poster),
    ("夜のおすすめ", Shape::Poster),
    ("Documentaries", Shape::Poster),
];
const CARDS: usize = 20;

const FIRST: [&str; 10] = [
    "Quiet", "Paper", "Northern", "Second", "Glass", "Hollow", "Borrowed", "Distant", "Copper",
    "Winter",
];
const SECOND: [&str; 12] = [
    "Harbor",
    "Orchard",
    "Signal",
    "Lanterns",
    "Cartographer",
    "Tide",
    "Almanac",
    "Station",
    "Meridian",
    "Garden",
    "Static",
    "Ferry",
];

/// Titles that test other scripts, long words and trimming, at (row, card).
const SPECIAL: [(usize, usize, &str); 8] = [
    (0, 2, "夜明けの灯台守と最後の航海"),
    (0, 3, "حارس المنارة القديمة"),
    (
        0,
        4,
        "Donaudampfschifffahrtsgesellschaftskapitänsmützenabzeichen",
    ),
    (1, 1, "雨の図書館"),
    (1, 2, "المدينة التي لا تنام أبدا"),
    (1, 3, "Straßenbahnhaltestellenwärterhäuschen"),
    (
        1,
        4,
        "The Long and Mostly Uneventful Voyage of the Second Best Ferry",
    ),
    (4, 0, "硝子の季節"),
];

const SEARCH: [&str; 10] = [
    "Quiet Harbor",
    "Paper Lanterns",
    "The Second Best Ferry",
    "Straßenbahn",
    "Café at the End of the Line",
    "夜明けの灯台守",
    "かんじの本",
    "حارس المنارة القديمة",
    "Winter Almanac",
    "👍 Approved",
];

const PLOTS: [&str; 4] = [
    "A lighthouse keeper finds a letter addressed to the next keeper, and the next keeper is not due for another \
     forty years. Somebody on the mainland already knows what it says.",
    "Two rival map makers agree to draw the same island without ever comparing notes, and the island starts to \
     disagree with both of them.",
    "The last night ferry of the season carries nine passengers, eight tickets and a piano nobody will admit to \
     owning.",
    "A radio operator keeps answering a station that closed before she was born. It has begun asking about the \
     weather.",
];

/// `pictures`: the folder make-assets.py filled. `search`: whether this host can open the Search page.
pub fn home(pictures: &Path, search: bool) -> Content {
    let card = |row: usize, column: usize, shape| {
        let n = row * CARDS + column;
        let special = SPECIAL
            .iter()
            .find(|(r, c, _)| (*r, *c) == (row, column))
            .map(|(_, _, title)| (*title).to_owned());
        // Coprime steps: no title comes up twice within the 120 pairs.
        let title = special.unwrap_or_else(|| {
            format!(
                "{} {}",
                FIRST[n % FIRST.len()],
                SECOND[(n + n / 60) % SECOND.len()]
            )
        });
        Card {
            title,
            metadata: format!(
                "{}  •  {}h {:02}m  •  Drama",
                1980 + (n * 7) % 46,
                1 + n % 2,
                (n * 13) % 60
            ),
            synopsis: PLOTS[n % PLOTS.len()].to_owned(),
            cast: "With Ada Fernwick, Tomas Quill and Ines Marlow".to_owned(),
            picture: pictures.join(format!("p{row}_{column}.jpg")),
            backdrop: pictures.join(format!("b{row}_{column}.jpg")),
            progress: (shape == Shape::Wide).then_some(0.08 + (n % 10) as f32 * 0.09),
        }
    };
    Content {
        rows: ROWS
            .iter()
            .enumerate()
            .map(|(row, &(title, shape))| Row {
                title: title.to_owned(),
                shape,
                cards: (0..CARDS).map(|column| card(row, column, shape)).collect(),
            })
            .collect(),
        tabs: [
            (Icon::Search, "Search"),
            (Icon::House, "Home"),
            (Icon::Film, "Movies"),
            (Icon::Tv, "TV Shows"),
            (Icon::Sparkles, "For You"),
            (Icon::Calendar, "Calendar"),
        ]
        .map(|(icon, name)| Tab {
            icon,
            name: name.to_owned(),
        })
        .into(),
        selected_tab: 1,
        search: search.then(|| SEARCH.map(str::to_owned).to_vec()),
    }
}
