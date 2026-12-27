//! What Search looks like.

use std::sync::LazyLock;

use bale_core::catalog::grid_list::Part;
use bale_core::layout_tokens::{LayoutPlatform, LayoutTokensTable, compute};
use ui::grid_content::{Clear, Control, Header, More, PersonItem, SearchField, State};
use ui::icon::Icon;
use ui::text_entry::{Field, Kind, Scope, Spec};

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
        let count = self.titles.count();
        if self.is_new || count != self.grid.drawn {
            if self.is_new || count < self.grid.drawn {
                self.grid.drawn = 0;
            }
            self.is_new = false;
            let (cards, names) = self.grid.draw_new(&self.titles);
            self.draw(cards);
            self.ask(names);
        }
        let state = self.state();
        self.draw(Draw::State(state));
        self.draw(Draw::More(match self.titles.failed() {
            Some(_) if count > 0 => More::Failed,
            _ if self.titles.awaits() == Some(Part::More) => More::Loading,
            _ => More::Idle,
        }));
    }

    fn state(&self) -> State {
        if self.is_blank() {
            State::Empty {
                heading: "Search your library".to_owned(),
                hint: text::description(&self.offered),
            }
        } else if self.titles.count() > 0 {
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
                hint: "Try a shorter title or a different filter.".to_owned(),
            }
        }
    }

    /// The titles aren't known yet; or there are none, and it isn't known yet whether there are people.
    fn is_searching(&self) -> bool {
        let knows_titles = self.titles.is_loaded() || self.titles.failed().is_some();
        !knows_titles || self.titles.count() == 0 && self.awaited_people.is_some()
    }

    /// The search failed, and nothing but Retry is there.
    pub(super) fn is_unavailable(&self) -> bool {
        self.titles.failed().is_some() && self.titles.count() == 0
    }

    fn has_people(&self) -> bool {
        self.people
            .as_ref()
            .is_some_and(|people| !people.is_empty())
    }

    /// The pills and the count, with a gap for the field and, once there is text, Clear.
    pub(super) fn show_header(&mut self) {
        let controls = self.offered.iter().map(|&media| Control {
            label: media.label().to_owned(),
            active: media == self.chosen,
            name: media.label().to_owned(),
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
        if self.is_blank() {
            return None;
        }
        // A failed search says so at once, whoever is still being looked for.
        if self.titles.failed().is_some() {
            return Some("Couldn't update results".to_owned());
        }
        if self.is_searching() {
            return Some("Searching…".to_owned());
        }
        let shown = self.titles.count() as u64;
        let (total, amount) = match self.total.map(u64::try_from) {
            // Among all are titles of kinds that Bale doesn't show, which the server counts.
            _ if self.chosen == Media::All && self.titles.has_more() => (shown, Amount::AtLeast),
            _ if self.chosen == Media::All => (shown, Amount::Exact),
            Some(Ok(total)) if self.is_total_exact => (total, Amount::Exact),
            Some(Ok(total)) => (total, Amount::About),
            // The server doesn't say.
            _ if self.titles.has_more() => (shown, Amount::AtLeast),
            _ => (shown, Amount::Exact),
        };
        Some(text::results(total, amount, self.has_people()))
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
