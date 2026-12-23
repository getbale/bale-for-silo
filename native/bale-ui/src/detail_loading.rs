//! What the title page shows in place of what it doesn't have yet (ui-components Loading): the skeleton of a page still
//! loading, and the episodes of a title whose seasons aren't known. Every placeholder is where the page draws what
//! replaces it, rounded to pixels the same way, so that nothing moves when that comes.

use crate::detail_page::{Section, SectionShape};
use crate::detail_rows::{card_left, rail_height, tab_height};
use crate::layout::{Layout, Slots};
use crate::trueline::{CardParts, Item, Rect, Screen, push_card};

/// What a loading page expects under its action row, when the host knows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LoadingShape {
    /// The cast.
    #[default]
    Movie,
    /// The episodes.
    Series,
    /// Only the info box and the actions.
    Nothing,
}

impl LoadingShape {
    /// By the host's word for it: an empty one is a movie.
    pub fn named(word: &str) -> Option<Self> {
        match word {
            "" | "movie" => Some(Self::Movie),
            "series" => Some(Self::Series),
            "none" => Some(Self::Nothing),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Movie => "movie",
            Self::Series => "series",
            Self::Nothing => "none",
        }
    }
}

/// What a placeholder stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stands {
    /// The logo, a line of text or a heading.
    Text,
    Action,
    /// A season tab.
    Tab,
    Episode,
    /// A cast photo.
    Photo,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placeholder {
    pub stands: Stands,
    /// Left, top, width and height, in pixels.
    pub rect: [f32; 4],
    pub radius: f32,
}

impl Placeholder {
    /// The same one `y` pixels further down.
    fn lowered(mut self, y: f32) -> Self {
        self.rect[1] += y;
        self
    }
}

/// The skeleton: the info box's lines and the action row, and under them what `shape` expects.
pub fn skeleton(layout: &Layout, scale: f32, shape: LoadingShape) -> Vec<Placeholder> {
    let px = |epx: f32| (epx * scale).round();
    let place = |stands, [x, y, w, h]: [f32; 4], radius: f32| Placeholder {
        stands,
        rect: [px(x), px(y), px(w), px(h)],
        radius: px(radius),
    };
    let left = layout.content_left;
    let text = |y: f32, width: f32, height: f32| {
        place(
            Stands::Text,
            [left, y, width, height],
            layout.body.size / 2.0,
        )
    };
    let line = layout.body.size;
    let lift = (layout.body.line - line) / 2.0;
    let logo = layout.logo.height() / 2.0;
    let wide = layout.synopsis_width;
    let mut places = vec![
        text(layout.logo.bottom - logo, layout.logo_width / 2.0, logo),
        text(layout.metadata.top + lift, wide / 2.0, line),
        text(layout.synopsis.top + lift, wide, line),
        text(
            layout.synopsis.top + layout.body.line + lift,
            wide * 0.75,
            line,
        ),
        text(layout.details.top + lift, wide / 3.0, line),
    ];
    let height = layout.button_height;
    let mut x = left;
    for width in [height * 3.0, height, height, height] {
        let rect = [x, layout.buttons.top, width, height];
        places.push(place(Stands::Action, rect, height / 2.0));
        x += width + layout.gap_s;
    }
    let top = layout.first_row_line;
    match shape {
        LoadingShape::Movie => {
            let size = layout.heading.size;
            let heading = top + (layout.heading.line - size) / 2.0;
            places.push(place(
                Stands::Text,
                [left, heading, wide / 3.0, size],
                size / 2.0,
            ));
            let cast = &layout.cast;
            places.extend((0..cast.count).map(|column| {
                let rect = [
                    card_left(cast, column as f32),
                    top + layout.heading_to_art,
                    cast.width,
                    cast.height,
                ];
                place(Stands::Photo, rect, cast.radius)
            }));
        }
        LoadingShape::Series => {
            let episodes = episodes(layout, scale).into_iter();
            places.extend(episodes.map(|place| place.lowered(px(top))));
        }
        LoadingShape::Nothing => {}
    }
    places
}

/// The episodes before their seasons are known, from their section's top: a pill where the season tabs start and a card
/// in every visible slot.
pub fn episodes(layout: &Layout, scale: f32) -> Vec<Placeholder> {
    let px = |epx: f32| (epx * scale).round();
    let tab = tab_height(layout);
    let Slots {
        count,
        width,
        height,
        radius,
        ..
    } = layout.wide;
    let pill = Placeholder {
        stands: Stands::Tab,
        rect: [px(layout.content_left), 0.0, px(3.0 * tab), px(tab)],
        radius: px(tab) / 2.0,
    };
    let top = px(tab + layout.gap_m);
    let cards = (0..count).map(|column| Placeholder {
        stands: Stands::Episode,
        rect: [
            px(card_left(&layout.wide, column as f32)),
            top,
            px(width),
            px(height),
        ],
        radius: px(radius),
    });
    std::iter::once(pill).chain(cards).collect()
}

/// The skeleton as a Trueline screen of `size` epx: its lines, its buttons and the row `shape` expects.
pub fn skeleton_screen(
    layout: &Layout,
    scale: f32,
    size: (f32, f32),
    shape: LoadingShape,
) -> Screen {
    let name = format!("Rust detail, loading ({})", shape.name());
    let mut screen = Screen::new(name, layout, size, true);
    let row = match shape {
        LoadingShape::Movie => Some(SectionShape::Cast),
        LoadingShape::Series => Some(SectionShape::Wide),
        LoadingShape::Nothing => None,
    };
    if let Some(shape) = row {
        let section = Section {
            shape,
            awaited: shape == SectionShape::Wide,
            ..Section::default()
        };
        let height = rail_height(layout, &section);
        let place = Rect::new(0.0, layout.first_row_line, size.0, height);
        screen.push(Item::new("row0", "row", "section 1, loading", place));
    }
    let places = skeleton(layout, scale, shape);
    push_placeholders(&mut screen, "row0", &places, scale, 0.0);
    screen
}

/// Adds `places` to a Trueline screen, `y` epx further down; `row`: the item of the row that the tab, the cards and the
/// photos are in.
pub fn push_placeholders(
    screen: &mut Screen,
    row: &str,
    places: &[Placeholder],
    scale: f32,
    y: f32,
) {
    for (at, place) in places.iter().enumerate() {
        let before = places[..at].iter();
        let k = before.filter(|p| p.stands == place.stands).count();
        let rect = Rect::from_px(place.rect, scale, (0.0, y));
        let item = |id: &str, kind, name| Item::new(format!("{id}{k}"), kind, name, rect);
        let in_row = |id: &str, kind, name| {
            let item = item(&format!("{row}-{id}"), kind, name);
            item.with("in", row)
        };
        match place.stands {
            Stands::Text => {
                let line = item("loading-line", "placeholder", "loading line");
                screen.push(line.with("edge", "left"));
            }
            Stands::Action => {
                let button = item("loading-action", "button", "loading action");
                let button = button.with("spaced", "actions");
                screen.push(match k {
                    0 => button.with("edge", "left"),
                    _ => button,
                });
            }
            Stands::Tab => {
                let tab = in_row("loading-tab", "pill", "loading tab");
                screen.push(tab.with("edge", "left"));
            }
            Stands::Photo => {
                let photo = in_row("loading-photo", "mark", "loading photo");
                screen.push(photo.with("spaced", "cast photos"));
            }
            Stands::Episode => {
                let parts = CardParts {
                    art: rect,
                    corner: place.radius / scale,
                    ..CardParts::default()
                };
                push_card(screen, &format!("{row}-loading-card{k}"), row, &parts);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detail_page::{SeasonTab, Section, SectionCard, SectionShape};
    use crate::detail_rows::art_top;
    use crate::layout::XBOX;
    use crate::pills::places;

    /// Windows of 1280, 1920 and 3840 pixels, and one that fits no whole pixel.
    const SCALES: [f32; 4] = [4.0 / 3.0, 2.0, 4.0, 1.7];

    fn standing(places: &[Placeholder], stands: Stands) -> Vec<[f32; 4]> {
        let places = places.iter().filter(|place| place.stands == stands);
        places.map(|place| place.rect).collect()
    }

    #[test]
    fn the_host_says_what_the_page_expects_and_an_empty_text_is_a_movie() {
        for (word, shape) in [
            ("", LoadingShape::Movie),
            ("movie", LoadingShape::Movie),
            ("series", LoadingShape::Series),
            ("none", LoadingShape::Nothing),
        ] {
            assert_eq!(LoadingShape::named(word), Some(shape));
        }
        assert_eq!(LoadingShape::named("season"), None);
        assert_eq!(LoadingShape::default(), LoadingShape::Movie);
        for shape in [
            LoadingShape::Movie,
            LoadingShape::Series,
            LoadingShape::Nothing,
        ] {
            assert_eq!(LoadingShape::named(shape.name()), Some(shape));
        }
    }

    #[test]
    fn every_shape_has_the_info_box_and_the_actions_and_its_own_first_row() {
        let layout = Layout::new(XBOX);
        let page = |shape| skeleton(&layout, 2.0, shape);
        let (movie, series, nothing) = (
            page(LoadingShape::Movie),
            page(LoadingShape::Series),
            page(LoadingShape::Nothing),
        );
        // Five lines and four buttons, the same in each; nothing more where the host expects nothing.
        assert_eq!(nothing.len(), 9);
        assert_eq!(movie[..9], nothing);
        assert_eq!(series[..9], nothing);
        let kinds = |places: &[Placeholder]| places.iter().map(|p| p.stands).collect::<Vec<_>>();
        assert_eq!(
            kinds(&nothing),
            [[Stands::Text; 5].as_slice(), &[Stands::Action; 4]].concat()
        );
        // A movie: a heading over the cast. A series: a season tab over the visible episodes.
        assert_eq!(
            kinds(&movie[9..]),
            [[Stands::Text].as_slice(), &[Stands::Photo; 8]].concat()
        );
        assert_eq!(
            kinds(&series[9..]),
            [[Stands::Tab].as_slice(), &[Stands::Episode; 4]].concat()
        );
        // On the first-row line, one card's place after the other.
        let line = (layout.first_row_line * 2.0).round();
        assert_eq!(standing(&series, Stands::Tab), [[108.0, line, 168.0, 56.0]]);
        let cards = standing(&series, Stands::Episode);
        assert_eq!(cards[0], [108.0, line + 88.0, 402.0, 226.0]);
        assert_eq!(cards[3][0] - cards[0][0], 3.0 * 434.0);
    }

    /// Nothing moves when the seasons and the episodes come: the pill is where the first tab starts, as high as a tab, and
    /// every card is a card's place.
    #[test]
    fn the_episodes_placeholders_are_where_the_first_tab_and_the_cards_come() {
        let layout = Layout::new(XBOX);
        let section = Section {
            shape: SectionShape::Wide,
            tabs: vec![SeasonTab::default(); 3],
            cards: vec![SectionCard::default(); 9],
            ..Section::default()
        };
        for scale in SCALES {
            let px = |epx: f32| (epx * scale).round();
            let waiting = episodes(&layout, scale);
            let widths = crate::pills::season_tab(px(layout.gap_m), 90.0, 40.0);
            let tabs = places(px(layout.content_left), px(layout.gap_s), [widths; 3], None);
            let pills = standing(&waiting, Stands::Tab);
            assert_eq!(pills.len(), 1);
            // The tabs' row starts at the section's top.
            assert_eq!(pills[0][..2], [tabs[0].0, 0.0]);
            assert_eq!(pills[0][3], px(tab_height(&layout)));
            // The view puts card `column` at these two, a tile as large as the art.
            let card = |column: usize| {
                let left = px(card_left(&layout.wide, column as f32));
                let top = px(art_top(&layout, &section));
                [left, top, px(layout.wide.width), px(layout.wide.height)]
            };
            let cards: Vec<_> = (0..layout.wide.count).map(card).collect();
            assert_eq!(standing(&waiting, Stands::Episode), cards);
        }
    }

    #[test]
    fn trueline_gets_the_skeleton_of_every_shape_as_the_page_it_stands_for() {
        let layout = Layout::new(XBOX);
        let size = (XBOX.width, XBOX.height);
        let screen = |shape| skeleton_screen(&layout, 2.0, size, shape);
        let ids = |shape| -> Vec<String> {
            let items = screen(shape).items.into_iter();
            items.map(|item| item.id).collect()
        };
        let numbered = |id: &str, count: usize| -> Vec<String> {
            (0..count).map(|k| format!("{id}{k}")).collect()
        };
        let info = [numbered("loading-line", 5), numbered("loading-action", 4)].concat();
        assert_eq!(ids(LoadingShape::Nothing), info);
        let row = vec!["row0".to_owned()];
        // The sixth line is the heading's.
        let cast = [
            vec!["loading-line5".to_owned()],
            numbered("row0-loading-photo", 8),
        ]
        .concat();
        assert_eq!(
            ids(LoadingShape::Movie),
            [row.clone(), info.clone(), cast].concat()
        );
        let episodes = [
            numbered("row0-loading-tab", 1),
            numbered("row0-loading-card", 4),
        ]
        .concat();
        assert_eq!(ids(LoadingShape::Series), [row, info, episodes].concat());

        // In epx, with the relations of a season tab and of the cards of a row.
        let json = screen(LoadingShape::Series).to_json();
        for part in [
            r#""name":"Rust detail, loading (series)""#,
            r#"{"id":"row0","kind":"row","name":"section 1, loading","x":0,"y":314.5,"w":960,"h":181}"#,
            r#"{"id":"row0-loading-tab0","kind":"pill","name":"loading tab","x":54,"y":314.5,"w":84,"h":28,"in":"row0","edge":"left"}"#,
            r#"{"id":"row0-loading-card3","kind":"card","name":"card","x":705,"y":358.5,"w":201,"h":113,"in":"row0","alike":"cards of row0","corner":"#,
        ] {
            assert!(json.contains(part), "{part} missing from {json}");
        }
    }

    #[test]
    fn a_series_skeleton_and_its_waiting_episodes_are_in_the_same_places() {
        let layout = Layout::new(XBOX);
        for scale in SCALES {
            let page = skeleton(&layout, scale, LoadingShape::Series);
            // The view puts a section's top on the first-row line.
            let line = (layout.first_row_line * scale).round();
            let waiting = episodes(&layout, scale).into_iter();
            let waiting: Vec<_> = waiting.map(|place| place.lowered(line)).collect();
            assert_eq!(page[9..], waiting);
        }
    }
}
