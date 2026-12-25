//! What a card shows in its art box, by the host's picture keys: a covering picture, or on a wide card without one the
//! title's logo or its whole poster (ui-components.md "Wide card art", ui-pages.md B.2 item 6 "Card art").

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::art::{PosterLook, TitleArtLook};
use crate::layout::Layout;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum CardArt {
    /// Nothing (yet): the card's rest fill.
    #[default]
    None,
    /// A picture covering the card: a poster on a poster card, a still or wide art on a wide one.
    Cover(String),
    /// The whole poster on a wide card, over its own edges.
    Poster(String),
    /// The title's logo centred over its wide art or poster blurred and dimmed; without a background over the rest
    /// fill, without a logo (title art off) the background alone.
    Title {
        logo: Option<String>,
        background: Option<String>,
    },
    /// The picture of an episode that isn't here, dark enough for the words over it: its own still, or its series' art;
    /// gray when it is missing.
    Gap {
        key: String,
        is_still: bool,
        is_gray: bool,
    },
}

/// The files of a [`CardArt`], all that can be had here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardArtFiles<'a> {
    Cover(&'a Path),
    Poster(&'a Path),
    Title {
        logo: Option<&'a Path>,
        background: Option<&'a Path>,
    },
    Gap {
        path: &'a Path,
        is_still: bool,
        is_gray: bool,
    },
}

impl CardArt {
    /// The picture keys it needs.
    pub fn keys(&self) -> impl Iterator<Item = &String> {
        let (first, second) = match self {
            Self::None => (None, None),
            Self::Cover(key) | Self::Poster(key) | Self::Gap { key, .. } => (Some(key), None),
            Self::Title { logo, background } => (logo.as_ref(), background.as_ref()),
        };
        first.into_iter().chain(second)
    }

    /// No picture will come: it has no key, or the host has answered that there is none.
    pub fn lost(&self, answered: &HashMap<String, Option<PathBuf>>) -> bool {
        self.keys().all(|key| answered.get(key) == Some(&None))
    }

    /// Its files among those the host has answered (`None` there: it could not be had). `None` while an answer is
    /// missing, and when the picture or the logo could not be had: the card stays on its rest fill. A background that
    /// could not be had is left out.
    pub fn files<'a>(
        &self,
        answered: &'a HashMap<String, Option<PathBuf>>,
    ) -> Option<CardArtFiles<'a>> {
        let file = |key: &String| answered.get(key)?.as_deref();
        Some(match self {
            Self::None => return None,
            Self::Cover(key) => CardArtFiles::Cover(file(key)?),
            Self::Poster(key) => CardArtFiles::Poster(file(key)?),
            Self::Gap {
                key,
                is_still,
                is_gray,
            } => CardArtFiles::Gap {
                path: file(key)?,
                is_still: *is_still,
                is_gray: *is_gray,
            },
            Self::Title { logo, background } => CardArtFiles::Title {
                logo: match logo {
                    Some(key) => Some(file(key)?),
                    None => None,
                },
                background: match background {
                    Some(key) => answered.get(key)?.as_deref(),
                    None => None,
                },
            },
        })
    }
}

/// How wide card art is drawn at one scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CardArtLook {
    pub title: TitleArtLook,
    pub poster: PosterLook,
    /// The blur of a series' art under an episode's date.
    pub gap_blur: f32,
}

/// How a picture under words is drawn: its blur (a Gaussian's standard deviation in pixels) and brightness.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GapLook {
    pub blur: f32,
    pub brightness: f32,
    pub is_gray: bool,
}

impl CardArtLook {
    /// The logo in 70 % x 60 % of the card, its background blurred 16 epx and dimmed to 40 %, its shadow black 50 % with
    /// the artwork shadow's 1.5u blur (a composition blur radius is taken as two standard deviations); a whole poster's
    /// edges blurred 12 epx and dimmed to 55 %; a series' art under an episode's date blurred 2u.
    pub fn new(layout: &Layout, scale: f32) -> Self {
        Self {
            title: TitleArtLook {
                logo_box: (0.70, 0.60),
                blur: 16.0 * scale,
                brightness: 0.40,
                shadow_blur: layout.artwork_shadow_blur * scale / 2.0,
                shadow_opacity: 0.50,
            },
            poster: PosterLook {
                blur: 12.0 * scale,
                brightness: 0.55,
            },
            gap_blur: layout.platform.height / 135.0 * scale,
        }
    }

    /// An own still keeps its shapes, so it is darker than the series' blurred art.
    pub fn gap(&self, is_still: bool, is_gray: bool) -> GapLook {
        let (blur, brightness) = if is_still {
            (0.0, 0.33)
        } else {
            (self.gap_blur, 0.50)
        };
        GapLook {
            blur,
            brightness,
            is_gray,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::art::{Image, title_art, whole_poster};
    use crate::layout::{XBOX, color};

    fn title(logo: Option<&str>, background: Option<&str>) -> CardArt {
        CardArt::Title {
            logo: logo.map(str::to_owned),
            background: background.map(str::to_owned),
        }
    }

    #[test]
    fn it_asks_for_every_picture_it_draws() {
        let keys = |art: CardArt| art.keys().cloned().collect::<Vec<_>>();
        assert!(keys(CardArt::None).is_empty());
        assert_eq!(keys(CardArt::Cover("c".into())), ["c"]);
        assert_eq!(keys(CardArt::Poster("p".into())), ["p"]);
        assert_eq!(keys(title(Some("l"), Some("b"))), ["l", "b"]);
        assert_eq!(keys(title(Some("l"), None)), ["l"]);
        assert_eq!(keys(title(None, Some("b"))), ["b"]);
    }

    #[test]
    fn an_own_still_stays_sharp_and_the_series_art_is_blurred() {
        // The Xbox at 1080p: u = 4 pixels.
        let look = CardArtLook::new(&Layout::new(XBOX), 2.0);
        let (still, series) = (look.gap(true, false), look.gap(false, true));
        assert_eq!((still.blur, still.brightness), (0.0, 0.33));
        assert_eq!((series.blur, series.brightness), (8.0, 0.50));
        assert!(!still.is_gray && series.is_gray);
    }

    #[test]
    fn it_waits_for_every_answer_and_only_a_background_can_be_missing() {
        let have = |key: &str| (key.to_owned(), Some(PathBuf::from(key)));
        let lost = |key: &str| (key.to_owned(), None);
        let both = title(Some("l"), Some("b"));

        assert_eq!(CardArt::None.files(&HashMap::new()), None);
        for art in [CardArt::Cover("l".into()), CardArt::Poster("l".into())] {
            assert_eq!(art.files(&HashMap::new()), None);
            assert_eq!(art.files(&[lost("l")].into()), None);
        }
        let answered = [have("l"), have("b")].into();
        let (logo, background) = (Some(Path::new("l")), Some(Path::new("b")));
        assert_eq!(
            CardArt::Cover("l".into()).files(&answered),
            Some(CardArtFiles::Cover(Path::new("l")))
        );
        assert_eq!(
            CardArt::Poster("l".into()).files(&answered),
            Some(CardArtFiles::Poster(Path::new("l")))
        );
        assert_eq!(
            both.files(&answered),
            Some(CardArtFiles::Title { logo, background })
        );

        assert_eq!(both.files(&[have("l")].into()), None);
        assert_eq!(both.files(&[have("b")].into()), None);
        assert_eq!(both.files(&[lost("l"), have("b")].into()), None);
        let logo_alone = Some(CardArtFiles::Title {
            logo,
            background: None,
        });
        assert_eq!(both.files(&[have("l"), lost("b")].into()), logo_alone);
        assert_eq!(title(Some("l"), None).files(&answered), logo_alone);
        assert_eq!(
            title(None, Some("b")).files(&answered),
            Some(CardArtFiles::Title {
                logo: None,
                background
            })
        );
    }

    #[test]
    fn a_picture_is_lost_without_a_key_or_once_the_host_has_none_and_not_while_it_is_on_its_way() {
        let photo = CardArt::Cover("p".into());
        assert!(CardArt::None.lost(&HashMap::new()));
        assert!(!photo.lost(&HashMap::new()));
        assert!(!photo.lost(&[("p".to_owned(), Some(PathBuf::from("p")))].into()));
        assert!(photo.lost(&[("p".to_owned(), None)].into()));
    }

    /// Saves the cards of steps 3 and 5 at the console's size, made from drawn pictures, to the folder
    /// `BALE_CARD_ART_OUT` names.
    #[test]
    #[ignore = "writes pictures for a person to look at"]
    fn save_sample_cards() {
        let folder = PathBuf::from(std::env::var_os("BALE_CARD_ART_OUT").expect("a folder"));
        let look = CardArtLook::new(&Layout::new(XBOX), 1.5);
        let card = (302, 170);
        let save = |name: &str, image: &Image| {
            let panel = color::PANEL.to_le_bytes();
            let mut ppm = format!("P6 {} {} 255\n", image.width, image.height).into_bytes();
            for pixel in image.data.as_chunks::<4>().0 {
                let keep = 255 - u32::from(pixel[3]);
                for c in [2, 1, 0] {
                    ppm.push(pixel[c] + (u32::from(panel[c]) * keep / 255) as u8);
                }
            }
            std::fs::write(folder.join(name), ppm).expect("written");
        };
        // A sky over hills with a sun, and a wordmark of bars.
        let scene = |width: usize, height: usize| {
            drawn(width, height, |x, y| {
                let hill = 0.62 + 0.12 * (x * 7.0).sin();
                let sun =
                    (x - 0.7).powi(2) * (width as f32 / height as f32).powi(2) + (y - 0.25).powi(2);
                if y > hill {
                    [40, 110 - (60.0 * y) as u8, 30, 255]
                } else if sun < 0.012 {
                    [120, 220, 255, 255]
                } else {
                    [200 - (120.0 * y) as u8, 90, 60 + (180.0 * y) as u8, 255]
                }
            })
        };
        let logo = drawn(211, 60, |x, _| {
            if (x * 9.0).fract() < 0.6 {
                [255; 4]
            } else {
                [0; 4]
            }
        });
        // Bright on its left edge, dark on its right one, with a band across both.
        let poster = drawn(113, 170, |x, y| match (x, y) {
            (_, y) if (0.45..0.6).contains(&y) => [60, 60, 230, 255],
            (x, _) if x < 0.5 => [90, 200, 240, 255],
            _ => [70, 40, 20, 255],
        });
        let landscape = scene(302, 120);
        save(
            "step3-logo-over-art.ppm",
            &title_art(Some(scene(302, 170)), Some(&logo), card, &look.title),
        );
        save(
            "step4-logo-alone.ppm",
            &title_art(None, Some(&logo), card, &look.title),
        );
        save(
            "step5-poster.ppm",
            &whole_poster(&poster, card, &look.poster),
        );
        save(
            "step5-poster-scene.ppm",
            &whole_poster(&scene(113, 170), card, &look.poster),
        );
        save(
            "step5-landscape.ppm",
            &whole_poster(&landscape, card, &look.poster),
        );
    }

    /// A picture whose BGRA pixels `at` gives for places from 0 to 1.
    fn drawn(width: usize, height: usize, at: impl Fn(f32, f32) -> [u8; 4]) -> Image {
        let pixels = (0..width * height).flat_map(|i| {
            at(
                (i % width) as f32 / width as f32,
                (i / width) as f32 / height as f32,
            )
        });
        Image {
            width,
            height,
            data: pixels.collect(),
        }
    }
}
