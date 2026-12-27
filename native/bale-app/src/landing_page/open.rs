//! Select on a card: what it opens.

use bale_core::catalog::landing::EXPLORE_ALL_KEY;

use super::{Feed, LandingPage};
use crate::grid_page::source::Source;
use crate::host::Request;

impl LandingPage {
    /// Explore all opens its row's page, a collection its titles, a title its page.
    pub(super) fn open_card(&mut self, row: usize, column: usize, id: &str) {
        let (library_id, media_scope) = match &self.feed {
            Feed::Library {
                library_id,
                media_scope,
                ..
            } => (Some(library_id.clone()), media_scope.clone()),
            Feed::Home { .. } | Feed::ForYou => (None, None),
        };
        let Some(section) = self.rows().get(row) else {
            return;
        };
        let request = match (section.cards.get(column), &section.explore) {
            (None, Some(explore)) if id == EXPLORE_ALL_KEY && section.offers_explore_all() => {
                Request::Grid {
                    source: Source::Section {
                        section_id: section.id.clone(),
                        title: section.title.clone(),
                        library_id: explore.library_id.clone(),
                        media_scope: explore.media_scope.clone(),
                        opens_in: section.library_id.clone(),
                    },
                }
            }
            (Some(card), _) if card.content_id == id => match &card.collection {
                Some(collection) => Request::Grid {
                    source: Source::Collection {
                        id: collection.id.clone(),
                        title: card.title.clone(),
                        user_collection: collection.user_collection,
                        library_id: library_id.or_else(|| collection.library_id.clone()),
                        media_scope,
                        library_type: None,
                    },
                },
                None => Request::Title {
                    content_id: card.content_id.clone(),
                    kind: Some(card.kind.clone()),
                    library: section.library_id.clone(),
                },
            },
            _ => return,
        };
        self.ask(request);
    }
}
