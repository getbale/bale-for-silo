//! What Back returns to: the pages that were opened and are not over yet, the last one on screen.

use bale_core::track_preferences::PlayerTrackChoiceReturn;

use super::host::Viewer;
use super::target::Target;
use crate::host::PlayedSeries;

/// A page, from its opening until nothing leads back to it.
#[derive(Debug)]
pub struct Page {
    /// The number it was made with.
    pub id: u64,
    pub target: Target,
    /// Whom it is for. None: whoever is signed in can change under it.
    pub viewer: Option<Viewer>,
    /// Of a title's page: the title that it has drawn, which an episode's series is.
    pub shown: Option<String>,
    /// What the player left for a title's page that hasn't come back yet.
    pub played: Option<PlayedSeries>,
    pub saved_tracks: Option<PlayerTrackChoiceReturn>,
}

impl Page {
    /// It still belongs to whoever uses Bale now.
    pub fn is_for(&self, now: Option<&Viewer>) -> bool {
        let Some(own) = &self.viewer else {
            return true;
        };
        self.target.is_sample_household()
            || now.is_some_and(|now| {
                now.session == own.session
                    && (self.target.has_own_bar() || now.profile == own.profile)
            })
    }

    /// The title that the page is about.
    pub fn title(&self) -> Option<&str> {
        let Target::Title(title) = &self.target else {
            return None;
        };
        Some(self.shown.as_deref().unwrap_or(&title.id))
    }
}

#[derive(Debug)]
pub enum Entry {
    /// The bar, and the page under it once the shell has asked for one.
    Shell {
        shell: Box<Page>,
        under: Option<Box<Page>>,
    },
    Page(Box<Page>),
    /// The host has what it plays.
    Player,
}

impl Entry {
    /// The pages of it.
    pub fn pages(&self) -> impl Iterator<Item = &Page> {
        let (first, second) = match self {
            Self::Shell { shell, under } => (Some(&**shell), under.as_deref()),
            Self::Page(page) => (Some(&**page), None),
            Self::Player => (None, None),
        };
        first.into_iter().chain(second)
    }

    fn page_mut(&mut self, id: u64) -> Option<&mut Page> {
        let (first, second) = match self {
            Self::Shell { shell, under } => (Some(&mut **shell), under.as_deref_mut()),
            Self::Page(page) => (Some(&mut **page), None),
            Self::Player => (None, None),
        };
        let mut pages = first.into_iter().chain(second);
        pages.find(|page| page.id == id)
    }

    /// The page over the shell, or in its place.
    pub fn page(&self) -> Option<&Page> {
        match self {
            Self::Page(page) => Some(page),
            _ => None,
        }
    }

    pub fn is_who_is_watching(&self) -> bool {
        self.page()
            .is_some_and(|page| matches!(page.target, Target::Profiles { .. }))
    }
}

#[derive(Debug, Default)]
pub struct Journal {
    entries: Vec<Entry>,
}

impl Journal {
    /// What is on screen.
    pub fn current(&self) -> Option<&Entry> {
        self.entries.last()
    }

    pub fn current_mut(&mut self) -> Option<&mut Entry> {
        self.entries.last_mut()
    }

    /// What Back returns to.
    pub fn below(&self) -> Option<&Entry> {
        self.entries.iter().nth_back(1)
    }

    pub fn can_go_back(&self) -> bool {
        self.entries.len() > 1
    }

    /// How many pages Back can go through, the one on screen too.
    #[cfg(any(test, feature = "debug-probes"))]
    pub fn depth(&self) -> usize {
        self.entries.len()
    }

    pub fn push(&mut self, entry: Entry) {
        self.entries.push(entry);
    }

    /// What was on screen has gone, and leads nowhere.
    pub fn pop(&mut self) -> Option<Entry> {
        self.entries.pop()
    }

    /// Nothing leads back to what is behind the page on screen.
    pub fn forget_what_is_behind(&mut self) {
        let behind = self.entries.len().saturating_sub(1);
        self.entries.drain(..behind);
    }

    /// What is on screen takes the place of what was there before.
    pub fn forget_the_one_below(&mut self) {
        if self.can_go_back() {
            self.entries.remove(self.entries.len() - 2);
        }
    }

    /// Takes everything, for a while.
    pub fn take(&mut self) -> Vec<Entry> {
        std::mem::take(&mut self.entries)
    }

    pub fn put_back(&mut self, entries: Vec<Entry>) {
        self.entries = entries;
    }

    pub fn page(&self, id: u64) -> Option<&Page> {
        let mut pages = self.entries.iter().flat_map(Entry::pages);
        pages.find(|page| page.id == id)
    }

    pub fn page_mut(&mut self, id: u64) -> Option<&mut Page> {
        self.entries.iter_mut().find_map(|entry| entry.page_mut(id))
    }

    /// This page is on screen: in the shell's place, or in the shell.
    pub fn is_on_screen(&self, id: u64) -> bool {
        self.current()
            .is_some_and(|entry| entry.pages().any(|page| page.id == id))
    }

    pub fn ids(&self) -> impl Iterator<Item = u64> {
        ids(&self.entries)
    }
}

pub fn ids(entries: &[Entry]) -> impl Iterator<Item = u64> {
    entries.iter().flat_map(Entry::pages).map(|page| page.id)
}
