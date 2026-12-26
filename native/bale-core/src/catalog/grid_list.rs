//! The cards a grid has loaded of its query, page by page, and where its reading stands (`GridList` in C#, under the state
//! of the grid pages, Search and Person). The exports are in `abi_grid_list.rs`.
//!
//! The list says what each read needs and takes its answer back. An answer counts only while the list waits for it: not
//! after its query was replaced, nor after the page was left.
//!
//! A list on screen is read again by a second one ([`GridList::refresh`]) that starts with the same cards, compares the
//! pages in their order and takes the first one's place only when one of them has changed.

use std::collections::HashMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::argument;
use super::card::Card;
use super::edits::{self, Flags, Restore};
use super::landing::Landing;
use super::rows::Row;

/// What a list can be told or asked for.
#[derive(Deserialize)]
#[serde(tag = "step", rename_all = "snake_case")]
enum Step {
    /// The query changed, and its first page is not asked for yet. `keep`: the cards stay until it is there.
    Reset {
        keep: bool,
    },
    /// Asks for the first page of a query. `keep` as in `Reset`.
    Begin {
        keep: bool,
    },
    /// Asks for the next page, after a failure only with `retry`.
    More {
        retry: bool,
    },
    /// Asks a second list's next read, until it has the title `until`, or its first page when no title is given. Once a
    /// page has changed it ends without the title at as many cards as were on screen.
    Again {
        until: Option<String>,
    },
    Apply(Answer),
    Fail {
        generation: i32,
        /// The grid is gone from the server.
        not_found: bool,
    },
    /// The page was left: the cards stay, and no answer that is still under way counts.
    Stop,
    /// The card menu set a title's flags, before the server has answered.
    Flags(Flags),
    /// The server refused the last flags of a title.
    Restore(Restore),
}

/// The facts of a page that was read; its cards come beside it unless it is `unchanged`.
#[derive(Deserialize)]
struct Answer {
    generation: i32,
    next: Option<Value>,
    digest: String,
    unchanged: bool,
}

/// Which pages of a query a read is for.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    First,
    More,
}

/// A page the list has.
#[derive(Clone)]
struct Held {
    digest: String,
    /// The number of cards up to its end.
    end: usize,
    /// The card menu has changed a card of it, which its digest doesn't know.
    edited: bool,
}

/// How far a second list got with the pages on screen, none of which has changed.
#[derive(Default)]
struct Compared {
    pages: usize,
    /// Where the page after them starts, as read again.
    next: Option<Value>,
}

#[derive(Default)]
pub struct GridList {
    page: Option<Landing>,
    /// `page` was not handed out yet.
    is_new: bool,
    reads: Vec<Held>,
    /// Where the page after the last one starts; None at the end.
    next: Option<Value>,
    generation: i32,
    loading: Option<Part>,
    loaded: bool,
    unavailable: bool,
    failed: Option<Part>,
    /// Each edited title's card before its last edit.
    before: HashMap<String, Arc<Card>>,
    /// Only in a second list, until a page has changed.
    compared: Option<Compared>,
    /// Only in a second list, until it is read: the edits since it was made. A page that is on its way may lack them.
    edits: Option<Vec<Flags>>,
    /// Only in a second list: how many cards were on screen when it was made.
    on_screen: usize,
}

/// What a list says after each step.
#[derive(Serialize)]
struct State<'a> {
    generation: i32,
    count: usize,
    /// False before the first page of a query that didn't keep the cards.
    has_page: bool,
    has_more: bool,
    loading: Option<Part>,
    loaded: bool,
    unavailable: bool,
    /// The read that failed; `More` also after a page that added nothing although others follow.
    failed: Option<Part>,
    /// A second list has only seen pages that are as on screen.
    same: bool,
    /// The answer counted.
    accepted: bool,
    /// The read the step asked for, None when there is none to make.
    request: Option<Request<'a>>,
}

/// Goes into the call as it is.
#[derive(Serialize)]
struct Request<'a> {
    generation: i32,
    after: Option<&'a Value>,
    shown: Option<&'a str>,
    /// It is not for a query's first page.
    append: bool,
}

/// A read the list asks for (`grid_calls::read`).
#[derive(Clone, Debug, PartialEq)]
pub struct Ask {
    pub generation: i32,
    pub after: Option<Value>,
    pub shown: Option<String>,
    /// It is not for a query's first page.
    pub append: bool,
}

/// A page that was read.
#[derive(Debug)]
pub struct Read {
    pub next: Option<Value>,
    pub digest: String,
    /// None when the page is still as the digest that was sent says.
    pub page: Option<Landing>,
    /// Of the whole query; None when the server doesn't say.
    pub total: Option<i64>,
    /// Whether a library's empty first page has titles behind its filter.
    pub library_has_items: Option<bool>,
}

/// A step's result: the state as JSON, and the cards if they are new.
#[derive(Debug)]
pub struct Stepped {
    pub state: Vec<u8>,
    pub cards: Option<Landing>,
}

impl GridList {
    /// A second list, to read the pages of this one again while it stays on screen.
    pub fn refresh(&self) -> Self {
        Self {
            page: self.page.clone(),
            is_new: true,
            reads: self.reads.clone(),
            next: self.next.clone(),
            before: self.before.clone(),
            compared: Some(Compared::default()),
            edits: Some(Vec::new()),
            on_screen: self.count(),
            ..Self::default()
        }
    }

    /// Asks for the first page of a query. The cards of the one before go.
    pub fn read_first(&mut self) -> Ask {
        self.reset(false);
        self.loading = Some(Part::First);
        self.ask()
    }

    /// Asks for the next page: None while one is on its way, at the end, and after a failure without `retry`.
    pub fn read_next(&mut self, retry: bool) -> Option<Ask> {
        self.more(retry).then(|| self.ask())
    }

    /// Asks for a second list's next read ([`refresh`](Self::refresh)), until it has the title `until`, or its first page
    /// when no title is given. None when it is done, and after a failure.
    pub fn read_again(&mut self, until: Option<&str>) -> Option<Ask> {
        self.again(until).then(|| self.ask())
    }

    fn ask(&self) -> Ask {
        let request = self.request();
        Ask {
            generation: request.generation,
            after: request.after.cloned(),
            shown: request.shown.map(str::to_owned),
            append: request.append,
        }
    }

    /// Takes the page that was asked for as this generation. False when it doesn't count any more.
    pub fn take(&mut self, generation: i32, read: Read) -> bool {
        let answer = Answer {
            generation,
            next: read.next,
            digest: read.digest,
            unchanged: read.page.is_none(),
        };
        self.apply(answer, read.page.as_ref()).unwrap_or(false)
    }

    /// The read that was asked for as this generation failed. False when that doesn't count any more. `gone`: the server
    /// has no such grid.
    pub fn refuse(&mut self, generation: i32, gone: bool) -> bool {
        self.fail(generation, gone)
    }

    /// The page was left: the cards stay, and no answer that is still under way counts.
    pub fn leave(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.loading = None;
    }

    /// The cards, as far as they are read.
    pub fn cards(&self) -> Option<&Landing> {
        self.page.as_ref()
    }

    /// The part that is on its way.
    pub fn awaits(&self) -> Option<Part> {
        self.loading
    }

    pub fn is_loading(&self) -> bool {
        self.loading.is_some()
    }

    /// The query's first page was read.
    pub fn is_loaded(&self) -> bool {
        self.loaded
    }

    /// The server has no such grid any more.
    pub fn is_unavailable(&self) -> bool {
        self.unavailable
    }

    /// The read that failed; `More` also after a page that added nothing although others follow.
    pub fn failed(&self) -> Option<Part> {
        self.failed
    }

    /// Every page a second list has read is as on screen.
    pub fn is_same(&self) -> bool {
        self.compared.is_some()
    }

    /// Takes one step. `page` holds the cards of the answer it brings.
    pub fn step(&mut self, step: &[u8], page: Option<&Landing>) -> Result<Stepped, String> {
        let (mut asks, mut accepted) = (false, false);
        match argument("grid list step", step)? {
            Step::Reset { keep } => self.reset(keep),
            Step::Begin { keep } => {
                self.reset(keep);
                self.loading = Some(Part::First);
                asks = true;
            }
            Step::More { retry } => asks = self.more(retry),
            Step::Again { until } => asks = self.again(until.as_deref()),
            Step::Apply(answer) => accepted = self.apply(answer, page)?,
            Step::Fail {
                generation,
                not_found,
            } => accepted = self.fail(generation, not_found),
            Step::Stop => self.leave(),
            Step::Flags(edit) => self.flag(edit),
            Step::Restore(edit) => self.restore(&edit),
        }
        let state = State {
            generation: self.generation,
            count: self.count(),
            has_page: self.page.is_some(),
            has_more: self.has_more(),
            loading: self.loading,
            loaded: self.loaded,
            unavailable: self.unavailable,
            failed: self.failed,
            same: self.compared.is_some(),
            accepted,
            request: asks.then(|| self.request()),
        };
        let state =
            serde_json::to_vec(&state).map_err(|_| "a grid list's state is no JSON".to_owned())?;
        let is_new = std::mem::take(&mut self.is_new);
        Ok(Stepped {
            state,
            cards: self.page.clone().filter(|_| is_new),
        })
    }

    fn reset(&mut self, keep: bool) {
        let old = std::mem::take(self);
        self.generation = old.generation.wrapping_add(1);
        if keep {
            self.page = old.page;
            self.is_new = old.is_new;
            self.before = old.before;
        }
    }

    fn more(&mut self, retry: bool) -> bool {
        let is_paused = self.failed.is_some() && !retry;
        if self.loading.is_some() || !self.has_more() || is_paused {
            return false;
        }
        self.loading = Some(Part::More);
        self.failed = None;
        true
    }

    /// The pages on screen come first, up to the one with the title. From the first changed one on the list is read as any
    /// other, but no further than what was on screen: a title that is gone would have it read to its end.
    fn again(&mut self, until: Option<&str>) -> bool {
        let found = until.and_then(|title| self.find(title));
        let is_stopped = self.loading.is_some() || self.failed.is_some() || self.unavailable;
        let asks = match (&self.compared, until, &found) {
            _ if is_stopped => false,
            (Some(Compared { pages: 0, .. }), ..) => true,
            (Some(Compared { next: None, .. }), ..) | (Some(_), None, _) => false,
            (Some(compared), Some(_), Some((index, _))) => {
                self.reads[compared.pages - 1].end <= *index
            }
            (Some(compared), Some(_), None) => compared.pages < self.reads.len(),
            (None, until, found) => {
                let is_missing = until.is_some() && found.is_none();
                is_missing && self.has_more() && self.count() < self.on_screen
            }
        };
        if asks {
            let is_first = matches!(self.compared, Some(Compared { pages: 0, .. }));
            self.loading = Some(if is_first { Part::First } else { Part::More });
        } else if !is_stopped {
            self.edits = None;
        }
        asks
    }

    /// What the read that was just asked for needs.
    fn request(&self) -> Request<'_> {
        let (after, shown) = match &self.compared {
            Some(compared) => {
                let on_screen = self.reads.get(compared.pages);
                // An edit undone elsewhere leaves the server's answer as it was, but not the card on screen.
                let on_screen = on_screen.filter(|read| !read.edited);
                (&compared.next, on_screen.map(|read| &*read.digest))
            }
            None => (&self.next, None),
        };
        Request {
            generation: self.generation,
            after: after.as_ref(),
            shown,
            append: self.loading == Some(Part::More),
        }
    }

    fn apply(&mut self, answer: Answer, page: Option<&Landing>) -> Result<bool, String> {
        let Some(part) = self.awaited(answer.generation) else {
            return Ok(false);
        };
        if answer.unchanged {
            let on_screen = self.reads.len();
            let compared = self.compared.as_mut();
            let compared = compared.filter(|compared| compared.pages < on_screen);
            let compared = compared.ok_or("only a page on screen can be unchanged")?;
            compared.pages += 1;
            compared.next = answer.next;
        } else {
            let page = page.ok_or("a page that changed needs its cards")?;
            if let Some(compared) = self.compared.take() {
                self.cut(compared.pages);
            }
            if part == Part::First {
                self.reads.clear();
                self.before.clear();
                self.page = None;
            }
            let had = self.count();
            let (page, edited) = self.with_edits(page);
            self.show(match &self.page {
                Some(cards) => cards.append(&page)?,
                None => page,
            });
            let end = self.count();
            self.reads.push(Held {
                digest: answer.digest,
                end,
                edited,
            });
            self.next = answer.next;
            // TvCatalogGrid.kt: a page that adds nothing stops the paging, or it would run on by itself.
            let is_stuck = part == Part::More && end == had && self.next.is_some();
            self.failed = is_stuck.then_some(Part::More);
        }
        self.loading = None;
        self.loaded = true;
        Ok(true)
    }

    fn fail(&mut self, generation: i32, not_found: bool) -> bool {
        let Some(part) = self.awaited(generation) else {
            return false;
        };
        self.loading = None;
        if not_found {
            self.unavailable = true;
            self.next = None;
        } else {
            self.failed = Some(part);
        }
        true
    }

    /// The read under way, if it is of this generation.
    fn awaited(&self, generation: i32) -> Option<Part> {
        self.loading.filter(|_| generation == self.generation)
    }

    /// The card menu set a title's flags, before the server has answered.
    pub fn flag(&mut self, edit: Flags) {
        if let Some((index, card)) = self.find(&edit.content_id)
            && let Some(page) = &self.page
        {
            self.before.insert(edit.content_id.clone(), card);
            let mut reads = self.reads.iter_mut();
            if let Some(read) = reads.find(|read| index < read.end) {
                read.edited = true;
            }
            self.show(page.with_rows(edits::flags(&page.rows, &edit)));
        }
        if let Some(edits) = &mut self.edits {
            edits.push(edit);
        }
    }

    /// The server refused the last flags of a title.
    pub fn restore(&mut self, edit: &Restore) {
        if let Some(edits) = &mut self.edits
            && let Some(last) = edits
                .iter()
                .rposition(|other| other.content_id == edit.content_id)
        {
            edits.remove(last);
        }
        if let Some(card) = self.before.remove(&edit.content_id)
            && let Some(page) = &self.page
        {
            let before = [Row {
                cards: vec![card],
                ..Row::default()
            }];
            self.show(page.with_rows(edits::restore(&page.rows, &before, edit)));
        }
    }

    /// A page as it came, with the edits that were made meanwhile, and whether it has any of them.
    fn with_edits(&mut self, page: &Landing) -> (Landing, bool) {
        let mut page = page.clone();
        let mut edited = false;
        for edit in self.edits.iter().flatten() {
            if let Some((_, card)) = find(&page, &edit.content_id) {
                self.before.insert(edit.content_id.clone(), card);
                page = page.with_rows(edits::flags(&page.rows, edit));
                edited = true;
            }
        }
        (page, edited)
    }

    /// Drops the cards behind the first `pages` pages.
    fn cut(&mut self, pages: usize) {
        self.reads.truncate(pages);
        let end = self.reads.last().map_or(0, |read| read.end);
        if let Some(page) = &self.page {
            let mut rows = page.rows.clone();
            for card in rows.iter_mut().flat_map(|row| row.cards.drain(end..)) {
                self.before.remove(&card.content_id);
            }
            rows.retain(|row| !row.cards.is_empty());
            self.page = Some(page.with_rows(rows));
        }
    }

    fn show(&mut self, page: Landing) {
        self.page = Some(page);
        self.is_new = true;
    }

    pub fn has_more(&self) -> bool {
        self.next.is_some() && !self.unavailable
    }

    pub fn count(&self) -> usize {
        let rows = self.page.as_ref().map_or(&[][..], |page| &page.rows);
        rows.iter().map(|row| row.cards.len()).sum()
    }

    fn find(&self, content_id: &str) -> Option<(usize, Arc<Card>)> {
        find(self.page.as_ref()?, content_id)
    }
}

/// A title's place among the cards of a page, and its card.
fn find(page: &Landing, content_id: &str) -> Option<(usize, Arc<Card>)> {
    let cards = page.rows.iter().flat_map(|row| &row.cards);
    let mut cards = cards.enumerate();
    let (index, card) = cards.find(|(_, card)| card.content_id == content_id)?;
    Some((index, card.clone()))
}

#[cfg(test)]
mod tests;
