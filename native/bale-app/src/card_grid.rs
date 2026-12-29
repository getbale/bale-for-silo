//! What the pages with a grid of cards share: the changes of the drawn page (`ui::win::grid::GridView`), and which cards it
//! shows, has focus on and comes back to.

use bale_core::catalog::address::Address;
use bale_core::catalog::card::Card;
use bale_core::catalog::grid_list::GridList;
use ui::grid_content::{Header, Item, More, Person, PersonItem, State};

use crate::card_menu::flags::Subject;
use crate::cards::{self, Drawn};
use crate::host::{Look, Request};
use crate::page::{REST, Step, Tickets};

/// The timer of the card with focus.
pub const CARD_RESTS: u8 = 0;

/// A change of the drawn page.
#[derive(Debug, PartialEq)]
pub enum Draw {
    Header(Header),
    State(State),
    /// The button under the message, or none.
    Action(Option<&'static str>),
    More(More),
    Items {
        drawn: Drawn,
        /// They follow the ones on screen.
        append: bool,
        /// The card with focus, and its line.
        focus: Option<(usize, usize)>,
    },
    /// One card anew in its place.
    Card {
        index: usize,
        item: Item,
    },
    /// A person's info box.
    Person(Person),
    /// Search's row of people.
    People(Vec<PersonItem>),
    /// Search's rail of titles to request.
    Requests(Vec<Item>),
    FocusItem(usize),
    FocusControl(usize),
    FocusPerson(usize),
    /// A title of the rail to request, and the slot of the rail it is put in.
    FocusRequest {
        index: usize,
        slot: usize,
    },
    /// Focus on what is under the header: a card, or the button under a message.
    FocusBody,
    /// The page times Select and Menu on a card itself (`ui::card_press`).
    TimeCards,
    /// Select on the card with focus, as if the page didn't time it.
    PressCard,
}

/// The card to come back to.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Place {
    pub id: Option<String>,
    pub index: usize,
    pub line: usize,
}

/// What the drawn page has of a list.
#[derive(Default)]
pub struct CardGrid {
    pub look: Look,
    /// Physical pixels to an epx.
    pub scale: f32,
    /// How many of the cards are drawn.
    pub drawn: usize,
    pub place: Place,
    /// The card with focus.
    focused: Option<usize>,
    has_host_focus: bool,
    tickets: Tickets,
    /// The ticket of the card that rests.
    rest: Option<u64>,
}

impl CardGrid {
    /// Draws the cards the drawn page doesn't have yet: all of them when `drawn` is 0, with focus on the card to come back
    /// to, when there is one. `total`: how many there are, as far as the server says.
    pub fn draw_new(&mut self, list: &GridList, total: Option<i64>) -> (Draw, Request) {
        let drawn = self.cards(list, self.drawn, usize::MAX);
        let total = total.and_then(|total| usize::try_from(total).ok());
        self.draw_cards(drawn, self.place_index(list), total)
    }

    /// The same for cards of another list. `index`: the card to come back to.
    pub fn draw_cards(
        &mut self,
        drawn: Drawn,
        index: Option<usize>,
        total: Option<usize>,
    ) -> (Draw, Request) {
        let from = self.drawn;
        self.drawn += drawn.items.len();
        let is_return = from == 0 && self.place.id.is_some();
        let index = index.filter(|_| is_return);
        let names = drawn.items.iter().map(|item| item.name.clone()).collect();
        let append = from > 0;
        let focus = index.map(|index| (index, self.place.line));
        let draw = Draw::Items {
            drawn,
            append,
            focus,
        };
        let names = Request::Names {
            names,
            append,
            total,
        };
        (draw, names)
    }

    /// Draws a title's card anew in its place.
    pub fn draw_again(&self, list: &GridList, id: &str) -> Option<Draw> {
        let index = index_of(list, id).filter(|index| *index < self.drawn)?;
        let item = self.cards(list, index, 1).items.pop()?;
        Some(Draw::Card { index, item })
    }

    fn cards(&self, list: &GridList, from: usize, count: usize) -> Drawn {
        let badges = self.look.badges.as_ref();
        list.cards().map_or_else(Drawn::default, |page| {
            cards::drawn(page, from, count, badges, self.scale)
        })
    }

    /// Focus is on this card, or on none. A card that keeps it for a moment has its title read ahead ([`Self::rested`]):
    /// what to wait for.
    pub fn focus<Draw, C>(&mut self, card: Option<usize>) -> Option<Step<Draw, C>> {
        self.focused = card;
        self.rest = card.map(|_| self.tickets.issue());
        self.rest.map(|ticket| Step::Wait {
            timer: CARD_RESTS,
            ticket,
            after: REST,
        })
    }

    /// The host's focus came to the page or left it.
    pub fn host_focus<Draw, C>(&mut self, has_focus: bool) -> Option<Step<Draw, C>> {
        self.has_host_focus = has_focus;
        if has_focus {
            self.focus(self.focused)
        } else {
            None
        }
    }

    /// Focus is among the cards, or elsewhere on the page that draws them.
    pub fn has_host_focus(&self) -> bool {
        self.has_host_focus
    }

    /// The card that has rested, whose title is to be read ahead. A collection's never does.
    pub fn rested<'a>(&self, list: &'a GridList, ticket: u64) -> Option<&'a Card> {
        let is_awaited = self.has_host_focus && self.rest == Some(ticket);
        let card = self.focused_card(list).filter(|_| is_awaited)?;
        card.collection.is_none().then_some(card)
    }

    /// What the menu of the card with focus is about.
    pub fn menu_subject(&self, list: &GridList) -> Option<Subject> {
        Subject::title(self.focused_card(list)?)
    }

    fn focused_card<'a>(&self, list: &'a GridList) -> Option<&'a Card> {
        card_at(list, self.focused?)
    }

    /// Where focus comes back to: the title's card, else the one now at the place it had.
    pub fn place_index(&self, list: &GridList) -> Option<usize> {
        let last = list.count().checked_sub(1)?;
        let found = self.place.id.as_deref().and_then(|id| index_of(list, id));
        Some(found.unwrap_or(self.place.index.min(last)))
    }

    /// The page left the screen.
    pub fn leave(&mut self) {
        self.drawn = 0;
        self.focused = None;
        self.rest = None;
    }
}

pub fn card_at(list: &GridList, index: usize) -> Option<&Card> {
    list.cards()?.cards().nth(index)
}

pub fn index_of(list: &GridList, id: &str) -> Option<usize> {
    list.cards()?.cards().position(|card| card.content_id == id)
}

/// The addresses of the pictures the drawn page wants by their keys.
pub fn pictures(list: &GridList, keys: Vec<String>) -> Vec<(String, Option<Address>)> {
    let addresses = list.cards().map(|cards| cards.pictures(&keys));
    let mut addresses = addresses.unwrap_or_default().into_iter();
    let keys = keys.into_iter();
    keys.map(|key| (key, addresses.next().flatten().cloned()))
        .collect()
}
