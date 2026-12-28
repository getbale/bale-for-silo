//! The pages of titles: a chain of similar ones, and what the player leaves for the page under it.

use super::Navigation;
use super::host::Host;
use super::journal::{Entry, Page};
use super::target::{Target, Title};

/// Where the page of a title chosen among a page's similar ones goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Similar {
    OnTop,
    TakesThePlace,
    /// The chain started with it: its page is the one that Back returns to.
    IsBelow,
}

impl Navigation {
    pub(super) fn open_title(
        &mut self,
        host: &mut dyn Host,
        from: u64,
        id: String,
        kind: Option<String>,
        library: Option<String>,
    ) {
        let title = Title {
            id,
            kind,
            library,
            ..Title::default()
        };
        self.open(host, Target::Title(title), Some(from));
    }

    /// A series, opened on one season and on one episode of it: the page rests its rail there.
    pub(super) fn open_episode(
        &mut self,
        host: &mut dyn Host,
        from: u64,
        series: String,
        season: i64,
        episode: Option<String>,
        library: Option<String>,
    ) {
        let title = Title {
            id: series,
            kind: Some("series".to_owned()),
            season: Some(season),
            episode,
            library,
            is_similar: false,
        };
        self.open(host, Target::Title(title), Some(from));
    }

    /// A title chosen among the similar ones of the page on screen: in no library, as they come from all of them. However
    /// long a chain of them gets, it adds one page to go back through (behavior-spec PM-Movie-4).
    pub(super) fn open_similar(
        &mut self,
        host: &mut dyn Host,
        from: u64,
        id: String,
        kind: Option<String>,
    ) {
        let way = self.similar(from, &id);
        if way == Similar::IsBelow {
            self.go_back();
            return;
        }
        let title = Title {
            id,
            kind,
            is_similar: true,
            ..Title::default()
        };
        let Some(page) = self.make(host, Target::Title(title), Some(from)) else {
            return;
        };
        self.arrive(Entry::Page(Box::new(page)));
        if way == Similar::TakesThePlace {
            self.journal.forget_the_one_below();
        }
    }

    fn similar(&self, from: u64, chosen: &str) -> Similar {
        let is_similar =
            matches!(self.target(from), Some(Target::Title(title)) if title.is_similar);
        if !is_similar {
            return Similar::OnTop;
        }
        let below = self.journal.below().and_then(Entry::page);
        if below.and_then(Page::title) == Some(chosen) {
            Similar::IsBelow
        } else {
            Similar::TakesThePlace
        }
    }

    /// The page has drawn this title.
    pub(super) fn title_shows(&mut self, page: u64, title: String) {
        if let Some(page) = self.journal.page_mut(page) {
            page.shown = Some(title);
        }
    }

    // ---- What the player leaves

    /// The page comes on screen. Whichever title's page comes next takes what the player left, so that a later one doesn't
    /// find it. A page that wasn't drawn since keeps the choices of tracks.
    pub(super) fn take_return(&mut self) {
        let Some(Entry::Page(page)) = self.journal.current_mut() else {
            return;
        };
        if !matches!(page.target, Target::Title(_)) {
            return;
        }
        page.played = self.played.take();
        if let Some(tracks) = self.saved_tracks.take() {
            page.saved_tracks = Some(tracks);
        }
    }

    pub(super) fn gave_return(&mut self, page: u64) {
        if let Some(page) = self.journal.page_mut(page) {
            page.played = None;
            page.saved_tracks = None;
        }
    }
}
