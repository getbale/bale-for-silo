//! What the pills, the menus and the letters do.

use bale_core::grid_calls::{FacetArguments, Facets, Filter, PersonalList};

use super::GridPage;
use super::filter;
use super::header::Pill;
use super::menu::{Menu, Outcome, Page};
use super::step::{Call, Step};
use crate::card_grid::{Draw, Place};
use crate::host::Request;

impl GridPage {
    pub(super) fn use_pill(&mut self, pill: Pill) {
        match pill {
            // TvPersonalScreens.kt TvFavoritesInline: focus stays on the pill through the reload.
            Pill::Movies => self.show_kind("movie", pill),
            Pill::TvShows => self.show_kind("series", pill),
            Pill::Sort => {
                let menu = self.menu_page().map(|page| Menu::sort(&page));
                self.show_menu(menu);
            }
            Pill::Filter => self.ask_facets(),
            Pill::Clear => {
                // TvLibraryBrowseControls.kt claims Filter before clearing.
                self.pill = Some(Pill::Filter);
                self.focus_pill(Pill::Filter);
                if let Some(query) = &self.query {
                    let filter = filter::without_facets(&query.filter);
                    self.change_query(filter, None);
                }
            }
            // The drawn page opens the letters itself.
            Pill::Jump => {}
        }
    }

    fn show_kind(&mut self, kind: &str, pill: Pill) {
        let Some(query) = &mut self.query else {
            return;
        };
        if query.media_type.as_deref() == Some(kind) {
            return;
        }
        query.media_type = Some(kind.to_owned());
        self.pill = Some(pill);
        self.start_query();
    }

    /// PM-Grid-3: a letter was picked. Focus goes to the first card there if the letters were opened from a card.
    pub(super) fn pick_letter(&mut self, entry: usize, from_card: bool) {
        self.pill = (!from_card).then_some(Pill::Jump);
        if let Some(query) = &self.query {
            let filter = query.filter.clone();
            self.set_query(filter, filter::letter_prefix(entry));
        }
    }

    /// The empty page's or the error's Clear filters: values and letter go, the sort stays. Focus goes to Sort from the
    /// empty page (TVLibraryGridView.swift:293-299), to Filter from the error.
    pub(super) fn clear_filters(&mut self) {
        self.pill = Some(match self.error() {
            Some(_) => Pill::Filter,
            None => Pill::Sort,
        });
        let Some(query) = &self.query else {
            return;
        };
        let filter = filter::without_facets(&query.filter);
        if filter == query.filter && query.name_prefix.is_none() {
            // Nothing to clear: the same query again, as tvOS's Clear does.
            self.reload();
        } else {
            self.set_query(filter, None);
        }
    }

    fn change_query(&mut self, filter: Filter, prefix: Option<String>) {
        let query = self.query.as_ref();
        if query.is_some_and(|query| query.filter != filter || query.name_prefix != prefix) {
            self.set_query(filter, prefix);
        }
    }

    fn set_query(&mut self, filter: Filter, prefix: Option<String>) {
        let Some(query) = &mut self.query else {
            return;
        };
        query.filter = filter.clone();
        query.name_prefix = prefix;
        if let Some(shared) = &self.shared {
            shared.replace(filter.clone());
        }
        if self.source.is_library() && self.preserve {
            self.ask(Request::SaveFilter { filter });
        }
        self.start_query();
    }

    /// The query is another one: what the server said about the one before is gone.
    fn start_query(&mut self) {
        self.reading.total = None;
        self.reading.library_has_items = None;
        self.show_header();
        self.reload();
    }

    /// Reads the list from its start, to be entered at the top.
    fn reload(&mut self) {
        self.grid.place = Place::default();
        self.refresh();
    }

    // ---- The menus

    /// The values the Filter menu offers come from the server each time.
    fn ask_facets(&mut self) {
        let Some(query) = self.query.as_ref().filter(|_| self.facets.is_none()) else {
            return;
        };
        let arguments = FacetArguments {
            library_id: query
                .library_id
                .clone()
                .filter(|_| query.collection_id.is_none()),
            collection_id: query.collection_id.clone(),
            user_collection: query.user_collection,
            personal_list: query.personal_list.map(|list| list_name(list).to_owned()),
        };
        let ticket = self.tickets.issue();
        self.facets = Some(ticket);
        self.steps
            .push(Step::Call(Call::Facets { ticket, arguments }));
    }

    pub(super) fn on_facets(&mut self, ticket: u64, facets: Option<Facets>) {
        if self.facets == Some(ticket) {
            self.facets = None;
            // Without an answer the values this client knows remain.
            let menu = self.menu_page().map(|page| Menu::filter(&page, facets));
            self.show_menu(menu);
        }
    }

    fn menu_page(&self) -> Option<Page<'_>> {
        Some(Page {
            source: &self.source,
            filter: &self.query.as_ref()?.filter,
            shown_ratings: &self.grid.look.ratings,
            preserve: self.preserve,
        })
    }

    fn show_menu(&mut self, menu: Option<Menu>) {
        if let Some(menu) = &menu {
            self.ask(Request::ShowMenu(menu.shown()));
        }
        self.menu = menu;
    }

    /// Something was done in the open menu. `None`: it changed nothing.
    pub(super) fn with_menu(&mut self, act: impl FnOnce(&mut Menu, &Page) -> Option<Outcome>) {
        let Some(mut menu) = self.menu.take() else {
            return;
        };
        let outcome = self.menu_page().and_then(|page| act(&mut menu, &page));
        match outcome {
            None => {}
            Some(Outcome::Rows) => self.ask(Request::UpdateMenu {
                rows: menu.shown().rows,
            }),
            Some(Outcome::Menu) => self.ask(Request::ShowMenu(menu.shown())),
            Some(Outcome::Preserve) => {
                self.preserve = !self.preserve;
                if let Some(page) = self.menu_page() {
                    menu.refresh(&page);
                }
                if let Some(query) = &self.query {
                    let filter = query.filter.clone();
                    let on = self.preserve;
                    self.ask(Request::Preserve { on, filter });
                }
                self.ask(Request::UpdateMenu {
                    rows: menu.shown().rows,
                });
            }
            Some(Outcome::Close) => {
                self.close_menu(&menu);
                return;
            }
            Some(Outcome::Take(filter)) => {
                self.close_menu(&menu);
                // The letter stays with another sort, and goes with other values, as on Android TV.
                let prefix = self
                    .query
                    .as_ref()
                    .and_then(|query| query.name_prefix.clone());
                self.change_query(filter, prefix.filter(|_| !menu.is_filter()));
                return;
            }
        }
        self.menu = Some(menu);
    }

    fn close_menu(&mut self, menu: &Menu) {
        self.ask(Request::CloseMenu);
        self.focus_pill(menu.pill());
    }

    pub(super) fn focus_pill(&mut self, pill: Pill) {
        if let Some(index) = self.pills.iter().position(|shown| *shown == pill) {
            self.steps.push(Step::Draw(Draw::FocusControl(index)));
        }
    }
}

/// The server's name of a saved list.
pub(super) fn list_name(list: PersonalList) -> &'static str {
    match list {
        PersonalList::Favorites => "favorites",
        PersonalList::Watchlist => "watchlist",
    }
}
