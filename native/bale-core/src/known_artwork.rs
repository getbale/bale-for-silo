//! What was last read of the two settings that decide what a wide card shows ([`ArtworkSettings`]), for the time before the
//! next read: that of this session, else what this Xbox remembers of the viewer.

use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::app_storage::profile::Remembered;
use crate::app_storage::{StoreError, Stores};
use crate::artwork_settings::{ArtworkSettings, EpisodeImages};

/// Whose settings they are.
#[derive(Clone, Copy, Debug)]
pub struct Whose<'a> {
    /// The session's number for whoever acts ([`crate::sign_in::Viewer::number`]).
    pub viewer: u64,
    /// The name that this Xbox remembers them by: the server's address, a line break and the profile. None: nobody acts, and
    /// nothing is remembered.
    pub key: Option<&'a str>,
}

/// One for a login: whoever acts next has other settings.
#[derive(Default)]
pub struct KnownArtwork(Mutex<Option<(u64, ArtworkSettings)>>);

impl KnownArtwork {
    pub fn known(&self, stores: &Stores, whose: Whose) -> ArtworkSettings {
        let mut state = self.lock();
        let known = of_session(&state, whose.viewer).or(remembered(stores, whose.key));
        *state = Some((whose.viewer, known));
        known
    }

    /// Takes what was read of them. What couldn't be read stays. An error: it counts in this session only.
    pub fn keep(
        &self,
        stores: &Stores,
        whose: Whose,
        read: ArtworkSettings,
    ) -> Result<(), StoreError> {
        let mut state = self.lock();
        let before = of_session(&state, whose.viewer);
        *state = Some((whose.viewer, read.or(before)));
        drop(state);
        let Some(key) = whose.key else {
            return Ok(());
        };
        let title_art = read
            .title_art
            .filter(|_| read.title_art != before.title_art);
        let title_art = title_art.map(|is_on| {
            let text = if is_on { "True" } else { "False" };
            Remembered::TitleArt.keep(stores, key, text)
        });
        let is_new = read.episode_images != before.episode_images;
        let images = Some(read.episode_images).filter(|_| is_new).and_then(name);
        let images = images.map(|text| Remembered::EpisodeImages.keep(stores, key, text));
        title_art.unwrap_or(Ok(())).and(images.unwrap_or(Ok(())))
    }

    fn lock(&self) -> MutexGuard<'_, Option<(u64, ArtworkSettings)>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn of_session(state: &Option<(u64, ArtworkSettings)>, viewer: u64) -> ArtworkSettings {
    let known = state.filter(|(whose, _)| *whose == viewer);
    known.map_or_else(ArtworkSettings::default, |(_, known)| known)
}

/// What can't be read was never remembered.
fn remembered(stores: &Stores, key: Option<&str>) -> ArtworkSettings {
    let read = |what: Remembered| what.read(stores, key?).ok().flatten();
    let title_art = read(Remembered::TitleArt);
    ArtworkSettings {
        title_art: title_art.and_then(|text| yes_or_no(text.trim())),
        episode_images: match read(Remembered::EpisodeImages).as_deref() {
            Some("hide") => EpisodeImages::HideUnwatched,
            Some("show") => EpisodeImages::Show,
            Some("unsupported") => EpisodeImages::Unsupported,
            _ => EpisodeImages::Unknown,
        },
    }
}

fn yes_or_no(text: &str) -> Option<bool> {
    if text.eq_ignore_ascii_case("true") {
        Some(true)
    } else {
        text.eq_ignore_ascii_case("false").then_some(false)
    }
}

fn name(images: EpisodeImages) -> Option<&'static str> {
    match images {
        EpisodeImages::Unknown => None,
        EpisodeImages::HideUnwatched => Some("hide"),
        EpisodeImages::Show => Some("show"),
        EpisodeImages::Unsupported => Some("unsupported"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app_storage::memory;
    use crate::app_storage::tests::broken_device;

    const SAM: Whose = Whose {
        viewer: 1,
        key: Some("https://silo.example/\nsam"),
    };
    const ROBIN: Whose = Whose {
        viewer: 2,
        key: Some("https://silo.example/\nrobin"),
    };

    fn settings(title_art: Option<bool>, episode_images: EpisodeImages) -> ArtworkSettings {
        ArtworkSettings {
            title_art,
            episode_images,
        }
    }

    #[test]
    fn what_was_read_is_there_for_the_next_page_and_after_a_restart() {
        let stores = memory::open();
        let session = KnownArtwork::default();
        assert_eq!(session.known(&stores, SAM), ArtworkSettings::default());
        for images in [
            EpisodeImages::HideUnwatched,
            EpisodeImages::Show,
            EpisodeImages::Unsupported,
        ] {
            for is_on in [true, false] {
                let read = settings(Some(is_on), images);
                session.keep(&stores, SAM, read).unwrap();
                assert_eq!(session.known(&stores, SAM), read);
                assert_eq!(KnownArtwork::default().known(&stores, SAM), read);
            }
        }
        assert_eq!(session.known(&stores, ROBIN), ArtworkSettings::default());
    }

    #[test]
    fn what_could_not_be_read_stays_as_it_was() {
        let stores = memory::open();
        let session = KnownArtwork::default();
        let first = settings(Some(false), EpisodeImages::Show);
        session.keep(&stores, SAM, first).unwrap();
        let unread = ArtworkSettings::default();
        session.keep(&stores, SAM, unread).unwrap();
        assert_eq!(session.known(&stores, SAM), first);
        let images_only = settings(None, EpisodeImages::HideUnwatched);
        session.keep(&stores, SAM, images_only).unwrap();
        let both = settings(Some(false), EpisodeImages::HideUnwatched);
        assert_eq!(session.known(&stores, SAM), both);
        assert_eq!(KnownArtwork::default().known(&stores, SAM), both);
    }

    #[test]
    fn what_this_session_read_goes_before_what_is_remembered() {
        let stores = memory::open();
        let session = KnownArtwork::default();
        let read = settings(Some(true), EpisodeImages::Unknown);
        session.keep(&stores, SAM, read).unwrap();
        let key = SAM.key.unwrap();
        Remembered::TitleArt.keep(&stores, key, "False").unwrap();
        Remembered::EpisodeImages
            .keep(&stores, key, "hide")
            .unwrap();
        let known = session.known(&stores, SAM);
        assert_eq!(known, settings(Some(true), EpisodeImages::HideUnwatched));
    }

    #[test]
    fn the_stored_texts_are_those_that_dotnet_read() {
        let stores = memory::open();
        let key = SAM.key.unwrap();
        for (text, known) in [
            ("True", Some(true)),
            (" false ", Some(false)),
            ("yes", None),
            ("", None),
        ] {
            Remembered::TitleArt.keep(&stores, key, text).unwrap();
            assert_eq!(KnownArtwork::default().known(&stores, SAM).title_art, known);
        }
        Remembered::EpisodeImages.keep(&stores, key, "?").unwrap();
        let known = KnownArtwork::default().known(&stores, SAM);
        assert_eq!(known.episode_images, EpisodeImages::Unknown);
    }

    /// Nobody acts yet, and the settings are the account's.
    #[test]
    fn nothing_is_remembered_of_nobody() {
        let stores = memory::open();
        let nobody = Whose {
            viewer: 0,
            key: None,
        };
        let session = KnownArtwork::default();
        let read = settings(Some(true), EpisodeImages::Show);
        session.keep(&stores, nobody, read).unwrap();
        assert_eq!(session.known(&stores, nobody), read);
        assert_eq!(
            KnownArtwork::default().known(&stores, nobody),
            ArtworkSettings::default()
        );
    }

    #[test]
    fn a_store_that_refuses_leaves_it_to_the_session() {
        let stores = broken_device();
        let session = KnownArtwork::default();
        assert_eq!(session.known(&stores, SAM), ArtworkSettings::default());
        let read = settings(Some(true), EpisodeImages::Show);
        assert!(session.keep(&stores, SAM, read).is_err());
        assert_eq!(session.known(&stores, SAM), read);
    }
}
