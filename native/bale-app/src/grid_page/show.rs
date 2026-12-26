//! What a grid page looks like in each of its states.

use bale_core::catalog::grid_list::Part;
use ui::grid_content::{More, State};

use super::GridPage;
use super::cards::{self, Drawn};
use super::source::{Empty, Source, UNAVAILABLE};
use super::step::{Draw, Request};
use super::{filter, header};

const CLEAR_FILTERS: &str = "Clear filters";
const FALLBACK_CAPTION: &str = "No recommendations yet — showing your saved titles.";

impl GridPage {
    /// Draws the cards the drawn page doesn't have yet, all of them without `append`, and the state of the list.
    pub(super) fn show(&mut self, append: bool) {
        if !append {
            self.drawn = 0;
        }
        if let Some(message) = self.error().map(str::to_owned) {
            let query = self.query.as_ref().filter(|_| self.source.is_library());
            let can_clear = query.is_some_and(|query| filter::can_clear(&query.filter));
            self.show_header();
            self.draw(Draw::Action(can_clear.then_some(CLEAR_FILTERS)));
            self.draw(Draw::State(State::Error { message }));
            return;
        }
        let list = &self.reading.list;
        let count = list.count();
        let (is_done, is_unavailable) = (list.is_loaded(), list.is_unavailable());
        if count > self.drawn || self.drawn == 0 {
            self.show_cards();
            self.drawn = count;
        }
        self.show_header();
        if is_unavailable {
            self.show_empty(UNAVAILABLE);
        } else if count == 0 && is_done {
            let has_items = self.reading.library_has_items;
            self.show_empty(self.source.empty(self.query.as_ref(), has_items));
        } else {
            self.draw(Draw::State(State::Content));
        }
        let list = &self.reading.list;
        self.draw(Draw::More(match list.failed() {
            Some(_) => More::Failed,
            None if list.is_loading() => More::Loading,
            None => More::Idle,
        }));
    }

    fn show_cards(&mut self) {
        let from = self.drawn;
        let drawn = self.drawn_cards(from, usize::MAX);
        let is_return = from == 0 && self.place.id.is_some();
        let index = self.place_index().filter(|_| is_return);
        let names = drawn.items.iter().map(|item| item.name.clone()).collect();
        self.draw(Draw::Items {
            drawn,
            append: from > 0,
            focus: index.map(|index| (index, self.place.line)),
        });
        self.ask(Request::Names {
            names,
            append: from > 0,
        });
    }

    fn drawn_cards(&self, from: usize, count: usize) -> Drawn {
        let cards = self.reading.list.cards();
        let badges = self.look.badges.as_ref();
        cards.map_or_else(Drawn::default, |cards| {
            cards::drawn(cards, from, count, badges, self.scale)
        })
    }

    /// Draws a title's card anew in its place.
    pub(super) fn show_card(&mut self, id: &str) {
        let index = self.index_of(id).filter(|index| *index < self.drawn);
        if let Some(index) = index
            && let Some(item) = self.drawn_cards(index, 1).items.pop()
        {
            self.draw(Draw::Card { index, item });
        }
    }

    pub(super) fn show_empty(&mut self, empty: Empty) {
        let action = empty.clear_filters.then_some(CLEAR_FILTERS);
        self.draw(Draw::Action(action));
        self.draw(Draw::State(State::Empty {
            heading: empty.heading.to_owned(),
            hint: empty.hint.to_owned(),
        }));
    }

    /// What the page says in place of the cards: the first page can't be read, or on a Collection any page.
    pub(super) fn error(&self) -> Option<&str> {
        match self.reading.list.failed()? {
            Part::First => Some(&self.reading.error),
            Part::More if matches!(self.source, Source::Collection { .. }) => {
                Some(self.source.failure().0)
            }
            Part::More => None,
        }
    }

    pub(super) fn show_header(&mut self) {
        let (source, query) = (&self.source, self.query.as_ref());
        let is_shown = self.error().is_none() || source.keeps_header_with_error();
        let query = query.filter(|_| is_shown);
        let count = self.count().filter(|_| is_shown);
        let caption = self.is_inline() && self.fallback;
        let caption = caption.then(|| FALLBACK_CAPTION.to_owned());
        let pills = header::pills(source, query);
        let header = header::header(source, query, &pills, count, caption);
        self.pills = pills;
        self.draw(Draw::Header(header));
    }

    /// The count after the title.
    fn count(&self) -> Option<String> {
        let (one, many, count) = self.counted()?;
        (count > 0).then(|| self.thousands.counted(count, one, many))
    }

    fn counted(&self) -> Option<(&'static str, &'static str, u64)> {
        let list = &self.reading.list;
        let total = self.reading.total.filter(|_| list.is_loaded());
        let total = total.and_then(|total| u64::try_from(total).ok());
        let shown = list.count() as u64;
        match self.source {
            Source::History {} | Source::Section { .. } => None,
            Source::Personal { .. } | Source::Library { .. } => Some(("item", "items", total?)),
            // The server doesn't say how many there are: counted once all are in.
            Source::Collection { .. } => {
                let is_whole = list.is_loaded()
                    && !list.is_loading()
                    && !list.has_more()
                    && list.failed().is_none();
                is_whole.then_some(("item", "items", shown))
            }
            Source::Collections { .. } => Some(("collection", "collections", shown)),
        }
    }

    /// The page and its query, for the debug server.
    pub fn describe(&self) -> String {
        let library = |id: Option<&str>| id.unwrap_or("all").to_owned();
        let title = self.source.title();
        let mut text = match (&self.source, &self.query) {
            (
                Source::Section {
                    section_id,
                    library_id,
                    ..
                },
                _,
            ) => format!(
                "library={} section={section_id} ({title})",
                library(library_id.as_deref())
            ),
            (source, Some(query)) => {
                let (field, direction) = filter::sort_labels(source, &query.filter);
                let mut text = format!(
                    "library={} section={title} sort={field}/{direction} filters={} match={} prefix={}",
                    library(query.library_id.as_deref()),
                    filter::active_facets(&query.filter),
                    query.filter.matching(),
                    query.name_prefix.as_deref().unwrap_or("All"),
                );
                if let Some(collection) = &query.collection_id {
                    text += &format!(" collection={collection}");
                }
                if let Source::Personal { list, .. } = source {
                    text += &format!(" list={}", super::controls::list_name(*list));
                }
                text
            }
            _ => format!("section={title}"),
        };
        if let Some(menu) = &self.menu {
            text += &format!(" menu=[{}]", menu.describe());
        }
        text
    }
}
