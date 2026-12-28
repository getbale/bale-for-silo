//! Scores as the server names them (`DisplayRating`) and the boxes the metadata line shows them in
//! (`RatingBoxes.Choose`, `LayoutColors.Rating`, `RustLandingItems.Ratings`).

use std::borrow::Cow;

use serde::Serialize;

use crate::dotnet::is_blank;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DisplayRating {
    pub source: Cow<'static, str>,
    pub name: Cow<'static, str>,
    pub display: String,
}

/// ui-pages.md B.1: the first two scores the server lists.
const MAX_SHOWN: usize = 2;

/// ui-tokens.yaml colors.rating, 0xAARRGGBB. `ink_to` differs from `ink` where the source's ink is a gradient.
#[derive(Clone, Copy, PartialEq)]
struct Colors {
    fill: u32,
    ink: u32,
    ink_to: u32,
    outline: u32,
    outline_opacity: f64,
}

impl Colors {
    /// A source's own colours; `None` for a source without.
    fn of(source: &str) -> Option<Self> {
        let colors = |fill, ink, ink_to, outline, outline_opacity| {
            Some(Self {
                fill,
                ink,
                ink_to,
                outline,
                outline_opacity,
            })
        };
        const BLACK: u32 = 0xFF00_0000;
        const WHITE: u32 = 0xFFFF_FFFF;
        match source {
            "imdb" => colors(0xFFF5_C518, BLACK, BLACK, BLACK, 1.0),
            "tmdb" => colors(0xFF0D_253F, 0xFF90_CEA1, 0xFF01_B4E4, 0xFF01_B4E4, 1.0),
            "rt_critic" | "rt_audience" => colors(0xFFFA_320A, WHITE, WHITE, WHITE, 0.70),
            "metacritic" => colors(0xFF66_CC33, BLACK, BLACK, BLACK, 1.0),
            "letterboxd" => colors(0xFF14_181C, 0xFFFF_8000, 0xFF40_BCF4, 0xFF40_BCF4, 1.0),
            "trakt" => colors(0xFFED_1C24, WHITE, WHITE, WHITE, 0.70),
            _ => None,
        }
    }

    const OTHER: Self = Self {
        fill: 0xFF2A_2C31,
        ink: 0xFFFF_FFFF,
        ink_to: 0xFFFF_FFFF,
        outline: 0xFFFF_FFFF,
        outline_opacity: 0.35,
    };

    fn outline_argb(&self) -> u32 {
        let alpha = self.outline_opacity * f64::from(self.outline >> 24);
        (alpha.round_ties_even() as u32) << 24 | (self.outline & 0x00FF_FFFF)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ScoreBox {
    pub text: String,
    /// The longest score of this source: its box is never narrower. A box that shows its source's name fits its text.
    pub sample: Option<&'static str>,
    pub fill: u32,
    pub ink: u32,
    pub ink_to: u32,
    pub outline: u32,
}

/// One of the scores that show.
struct Shown<'a> {
    rating: &'a DisplayRating,
    /// None for a source without colours of its own.
    colors: Option<Colors>,
    /// The other score has the same colours.
    shares_colors: bool,
}

fn shown(ratings: &[DisplayRating]) -> Vec<Shown<'_>> {
    let ratings = ratings
        .iter()
        .filter(|rating| !is_blank(Some(&rating.display)));
    let mut shown: Vec<Shown> = ratings
        .take(MAX_SHOWN)
        .map(|rating| Shown {
            rating,
            colors: Colors::of(&rating.source),
            shares_colors: false,
        })
        .collect();
    if let [first, second] = &mut shown[..] {
        first.shares_colors = first.colors == second.colors;
        second.shares_colors = first.shares_colors;
    }
    shown
}

impl<'a> Shown<'a> {
    fn name(&self) -> &'a str {
        match &*self.rating.source {
            // Both Rotten Tomatoes scores: short names, whatever the server calls them (owner 12-11).
            "rt_critic" if self.shares_colors => "RT",
            "rt_audience" if self.shares_colors => "RTA",
            source if is_blank(Some(&self.rating.name)) => source.trim(),
            _ => self.rating.name.trim(),
        }
    }

    fn score(&self) -> &'a str {
        match self.rating.display.trim() {
            // So that a perfect score fits its source's box.
            "10.0" => "10",
            score => score,
        }
    }
}

/// Each score in its source's colours, with the source's name only where the colours don't tell it.
pub fn score_boxes(ratings: &[DisplayRating]) -> Vec<ScoreBox> {
    let boxes = shown(ratings).into_iter().map(|shown| {
        let score = shown.score();
        let name = Some(shown.name())
            .filter(|name| !name.is_empty() && (shown.colors.is_none() || shown.shares_colors));
        let colors = shown.colors.unwrap_or(Colors::OTHER);
        ScoreBox {
            text: name.map_or_else(|| score.to_owned(), |name| format!("{name} {score}")),
            sample: match name {
                Some(_) => None,
                None => widest_score(&shown.rating.source),
            },
            fill: colors.fill,
            ink: colors.ink,
            ink_to: colors.ink_to,
            outline: colors.outline_argb(),
        }
    });
    boxes.collect()
}

/// The same scores where no box is drawn: "IMDb 7.6".
pub fn score_texts(ratings: &[DisplayRating]) -> Vec<String> {
    let texts = shown(ratings).into_iter();
    let texts = texts.map(|shown| format!("{} {}", shown.name(), shown.score()));
    texts.collect()
}

/// 4 is Inter's widest figure.
fn widest_score(source: &str) -> Option<&'static str> {
    match source {
        "imdb" | "tmdb" | "letterboxd" => Some("4.4"),
        "rt_critic" | "rt_audience" | "trakt" => Some("100%"),
        "metacritic" => Some("100"),
        _ => None,
    }
}

// A landing's cards only have IMDb and TMDB scores, so the comparison with C# doesn't reach the rest. After
// RatingBoxesTests.cs.
#[cfg(test)]
mod tests {
    use super::*;

    fn boxes(ratings: &[(&'static str, &'static str, &str)]) -> Vec<ScoreBox> {
        let ratings: Vec<DisplayRating> = ratings
            .iter()
            .map(|&(source, name, display)| DisplayRating {
                source: source.into(),
                name: name.into(),
                display: display.to_owned(),
            })
            .collect();
        score_boxes(&ratings)
    }

    fn texts(ratings: &[(&'static str, &'static str, &str)]) -> Vec<String> {
        let boxes = boxes(ratings).into_iter();
        boxes.map(|shown| shown.text).collect()
    }

    const RT: (&str, &str, &str) = ("rt_critic", "Tomatoes", "95%");
    const RTA: (&str, &str, &str) = ("rt_audience", "RT Audience", "88%");
    const IMDB: (&str, &str, &str) = ("imdb", "IMDb", " 10.0 ");

    #[test]
    fn the_first_two_scores_show() {
        assert_eq!(
            texts(&[("tmdb", "TMDB", " "), IMDB, RT, RTA]),
            ["10", "95%"]
        );
        assert!(texts(&[]).is_empty());
    }

    #[test]
    fn a_name_shows_where_the_colours_do_not_tell_the_source() {
        assert_eq!(texts(&[RT, RTA]), ["RT 95%", "RTA 88%"]);
        assert_eq!(
            texts(&[("kinopoisk", " Kinopoisk ", "7.9")]),
            ["Kinopoisk 7.9"]
        );
        assert_eq!(texts(&[(" own ", "", "7.9")]), ["own 7.9"]);
        assert_eq!(texts(&[("", " ", "7.9")]), ["7.9"]);
        assert_eq!(texts(&[("a", "A", "1"), ("b", "B", "2")]), ["A 1", "B 2"]);
    }

    #[test]
    fn a_box_has_its_sources_width_and_colours() {
        let [rt, imdb] = &boxes(&[RT, IMDB])[..] else {
            panic!("two boxes");
        };
        assert_eq!((rt.sample, imdb.sample), (Some("100%"), Some("4.4")));
        assert_eq!((imdb.fill, imdb.outline), (0xFFF5_C518, 0xFF00_0000));
        assert_eq!(rt.outline & 0x00FF_FFFF, 0x00FF_FFFF);
        assert!(boxes(&[RT, RTA]).iter().all(|shown| shown.sample.is_none()));
        let other = &boxes(&[("kinopoisk", "K", "7.9")])[0];
        assert_eq!((other.outline, other.sample), (0x59FF_FFFF, None));
    }

    /// Every source that the spec has colours for has them here; every other source has those of `other`.
    #[test]
    fn each_sources_colours_are_the_specs() {
        use crate::layout_tokens::test_spec::{argb, number, spec};
        let spec = spec("xbox");
        let sources = spec["colors"]["rating"].as_object().unwrap();
        assert!(sources.contains_key("other"));
        assert!(Colors::of("other").is_none() && Colors::of("not_a_source").is_none());
        for (source, expected) in sources {
            let own = Colors::of(source);
            assert_eq!(own.is_some(), source != "other", "{source}");
            let colors = own.unwrap_or(Colors::OTHER);
            assert_eq!(colors.fill, argb(&expected["fill"]), "{source}");
            assert_eq!(colors.ink, argb(&expected["ink"]), "{source}");
            // A plain ink and an opaque outline are left out of the spec.
            let ink_to = expected.get("ink_to").unwrap_or(&expected["ink"]);
            assert_eq!(colors.ink_to, argb(ink_to), "{source}");
            assert_eq!(colors.outline, argb(&expected["outline"]), "{source}");
            let opacity = expected.get("outline_alpha").map_or(1.0, number);
            assert_eq!(colors.outline_opacity, opacity, "{source}");
        }
        // No source that the spec doesn't know.
        let known = [
            "imdb",
            "tmdb",
            "rt_critic",
            "rt_audience",
            "metacritic",
            "letterboxd",
            "trakt",
        ];
        assert_eq!(sources.len(), known.len() + 1);
        assert!(known.iter().all(|&source| sources.contains_key(source)));
    }
}
