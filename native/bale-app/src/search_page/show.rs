//! What Search looks like.

use std::sync::LazyLock;

use bale_core::catalog::grid_list::Part;
use bale_core::layout_tokens::{LayoutPlatform, LayoutTokensTable, compute};
use ui::grid_content::{Clear, Control, Header, More, PersonItem, SearchField, State};
use ui::icon::Icon;
use ui::text_entry::{Field, Kind, Scope, Spec};

use super::filter::Filter;
use super::text::{self, Amount};
use super::{At, FIELD, SearchPage};
use crate::card_grid::Draw;
use crate::media::Media;

static TOKENS: LazyLock<LayoutTokensTable> =
    LazyLock::new(|| compute(LayoutPlatform::XBOX).expect("the Xbox has a layout"));

/// The longest text that is searched for, in UTF-16 units: the field has no limit of its own.
const LONGEST_SEARCH: usize = 4096;
const UNAVAILABLE: &str = "Search is unavailable";

impl SearchPage {
    /// Draws the page as it is now: of the cards only those the drawn page doesn't have yet.
    pub(super) fn show(&mut self) {
        self.show_header();
        self.show_people();
        let count = self.card_count();
        if self.is_new || count != self.grid.drawn {
            if self.is_new || count < self.grid.drawn {
                self.grid.drawn = 0;
            }
            self.is_new = false;
            let (cards, names) = if self.is_request_filter() {
                self.draw_grid_requests()
            } else {
                self.grid
                    .draw_new(&self.titles, self.total.filter(|_| self.is_total_exact))
            };
            self.draw(cards);
            self.ask(names);
        }
        let rail = self.rail();
        self.rail_count = rail.len();
        self.draw(Draw::Requests(rail));
        let state = self.state();
        self.draw(Draw::State(state));
        self.draw(Draw::More(if self.is_failed() && count > 0 {
            More::Failed
        } else if self.is_reading_on() {
            More::Loading
        } else {
            More::Idle
        }));
    }

    fn state(&self) -> State {
        if self.is_idle() {
            State::Empty {
                heading: "Search your library".to_owned(),
                hint: text::description(&self.offered),
            }
        } else if self.card_count() > 0 {
            State::Content
        } else if self.is_unavailable() {
            State::Error {
                message: UNAVAILABLE.to_owned(),
            }
        } else if self.is_searching() {
            State::Loading
        } else if self.has_people() {
            // They are the answer.
            State::Content
        } else {
            State::Empty {
                heading: format!("No matches for “{}”", self.query()),
                hint: if self.rail_count > 0 {
                    "You can request a title below."
                } else {
                    "Try a shorter title or a different filter."
                }
                .to_owned(),
            }
        }
    }

    /// The titles aren't known yet; or there are none, and it isn't known yet whether there is something else.
    fn is_searching(&self) -> bool {
        let knows_titles = self.is_loaded() || self.is_failed();
        // People alone are an answer, whatever comes below them.
        let awaits_requests = self.to_request.is_awaited() && !self.has_people();
        let awaits_others = self.awaited_people.is_some() || awaits_requests;
        !knows_titles || self.card_count() == 0 && awaits_others
    }

    /// A page of the grid failed.
    pub(super) fn is_failed(&self) -> bool {
        if self.is_request_filter() {
            self.to_request.is_failed()
        } else {
            self.titles.failed().is_some()
        }
    }

    /// The grid's next page is on its way.
    fn is_reading_on(&self) -> bool {
        if self.is_request_filter() {
            self.to_request.is_loaded() && self.to_request.is_awaited()
        } else {
            self.titles.awaits() == Some(Part::More)
        }
    }

    /// The search failed, and nothing but Retry is there.
    pub(super) fn is_unavailable(&self) -> bool {
        self.is_failed() && self.card_count() == 0
    }

    fn has_people(&self) -> bool {
        self.people
            .as_ref()
            .is_some_and(|people| !people.is_empty())
    }

    /// The pills and the count, with a gap for the field and, once there is text, Clear.
    pub(super) fn show_header(&mut self) {
        let controls = self.filters().into_iter().map(|filter| Control {
            label: filter.label().to_owned(),
            active: filter == self.chosen,
            name: filter.label().to_owned(),
            ..Control::default()
        });
        let clear = match self.at {
            _ if self.text.is_empty() => Clear::Hidden,
            At::Clear if self.has_host_focus => Clear::Focused,
            _ => Clear::Shown,
        };
        let header = Header {
            count: self.status(),
            controls: controls.collect(),
            field: Some(SearchField {
                width: TOKENS.search_field_width as f32,
                clear,
            }),
            ..Header::default()
        };
        self.draw(Draw::Header(header));
    }

    fn status(&self) -> Option<String> {
        if self.is_idle() {
            return None;
        }
        // A failed search says so at once, whoever is still being looked for.
        if self.is_failed() {
            return Some("Couldn't update results".to_owned());
        }
        if self.is_searching() {
            return Some("Searching…".to_owned());
        }
        let shown = self.card_count() as u64;
        if self.is_request_filter() {
            let has_more = self.to_request.has_more();
            return Some(text::to_request(shown, has_more, &self.thousands));
        }
        let is_all = self.chosen == Filter::Library(Media::All);
        let (total, amount) = match self.total.map(u64::try_from) {
            // Among all are titles of kinds that Bale doesn't show, which the server counts.
            _ if is_all && self.titles.has_more() => (shown, Amount::AtLeast),
            _ if is_all => (shown, Amount::Exact),
            Some(Ok(total)) if self.is_total_exact => (total, Amount::Exact),
            Some(Ok(total)) => (total, Amount::About),
            // The server doesn't say.
            _ if self.titles.has_more() => (shown, Amount::AtLeast),
            _ => (shown, Amount::Exact),
        };
        Some(text::results(
            total,
            amount,
            self.has_people(),
            &self.thousands,
        ))
    }

    fn show_people(&mut self) {
        let people = self.people.iter().flatten().map(|person| PersonItem {
            name: person.name.clone(),
            picture: person.photo.as_ref().map(|photo| photo.key().to_owned()),
        });
        let people = people.collect();
        self.draw(Draw::People(people));
    }

    /// The field, with the hint that names what there is to find.
    pub(super) fn define_field(&mut self) {
        let field = Field {
            spec: Spec {
                id: FIELD.to_owned(),
                scope: Scope::Search,
                limit: LONGEST_SEARCH,
                ..Spec::default()
            },
            kind: Kind::Search,
            icon: Some(Icon::Search),
            placeholder: text::placeholder(&self.offered),
        };
        self.fields.define(vec![field], &mut self.steps);
    }
}
