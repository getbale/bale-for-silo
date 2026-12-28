//! Settings › Accounts (ui-pages.md B.2 item 8; TVAccountsSettingsView.swift): one column with the accounts of each server
//! on this Xbox, to sign out of them, sign in again, or add and remove a server. Change account is where the viewer goes
//! from one account to another. The host keeps the accounts and changes them; the page says what the viewer chose.

mod questions;
mod rows;

use std::convert::Infallible;

use bale_core::api::{Api, ApiError};
use bale_core::region_formats::Grouping;
use bale_core::saved_servers::SavedServerState;
use bale_core::session_memory::Memory;
use ui::input::Action;
use ui::settings_content;

use self::questions::Question;
use self::rows::{RowId, Shown};
use crate::drawn_focus::DrawnFocus;
use crate::host::{Attach, Request, Told};
use crate::page::{self, Page};
use crate::saved_accounts::CANT_CHANGE;
use crate::settings_page::Draw;

pub type Event = page::Event<settings_content::Event, NoCall>;
pub type Step = page::Step<Draw, NoCall>;

const TITLE: &str = "Accounts";

/// The page asks the server nothing itself.
#[derive(Debug, PartialEq)]
pub enum NoCall {}

impl page::Call for NoCall {
    type Answer = Infallible;

    fn name(&self) -> &'static str {
        match *self {}
    }

    fn make(&self, _: Api, _: &Memory) -> Result<Infallible, ApiError> {
        match *self {}
    }
}

/// What the host is doing for the page.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Change {
    Switch,
    SignOut,
    RemoveServer,
}

impl Change {
    fn failure(self) -> &'static str {
        match self {
            Self::Switch => CANT_CHANGE,
            Self::SignOut => "Silo couldn't sign out of that account. Please try again.",
            Self::RemoveServer => {
                "Signing out of one of its accounts didn't finish, so the server is still saved. Try again."
            }
        }
    }
}

#[derive(Default)]
pub struct AccountsPage {
    saved: SavedServerState,
    /// What came while the host works for the page: the rows change when it is done.
    saved_later: Option<SavedServerState>,
    thousands: Grouping,
    shown: Shown,
    /// Where focus is, and comes back to; None: the page was never shown.
    target: Option<RowId>,
    focus: DrawnFocus,
    /// Why the last change failed: it stands where the rows say what they do.
    error: Option<&'static str>,
    question: Option<Question>,
    changing: Option<Change>,
    is_open: bool,
    steps: Vec<Step>,
}

impl AccountsPage {
    fn open(&mut self, attach: Attach) {
        self.is_open = attach.current;
        self.ask(Request::Page {
            title: TITLE.to_owned(),
        });
        self.saved = attach.saved.unwrap_or_default();
        self.saved_later = None;
        self.thousands = attach.thousands;
        self.error = None;
        self.changing = None;
        // The drawn page is a new one, and has its focus on the first row once it has rows.
        self.shown = Shown::default();
        self.focus = DrawnFocus::starts_at((0, Some(0)));
    }

    fn close(&mut self) {
        self.is_open = false;
        self.question = None;
    }

    /// Draws what is new since the last event, and puts focus where it belongs.
    fn update(&mut self) {
        let shown = Shown::of(&self.saved, &self.thousands, self.error);
        if shown.content != self.shown.content {
            self.draw(Draw::Content(shown.content.clone()));
        }
        self.shown = shown;
        let target = self.target.take();
        let index = target.and_then(|row| self.shown.index(&row));
        let index = index.unwrap_or_else(|| self.shown.entry());
        self.target = self.shown.rows.get(index).cloned();
        if self.focus.put((0, Some(index))) {
            self.draw(Draw::Focus {
                category: 0,
                row: Some(index),
            });
        }
    }

    // ---- The drawn page's events

    fn on_drawn(&mut self, event: settings_content::Event) {
        use settings_content::Event;
        match event {
            Event::RowFocus { row, name, .. } => self.on_focus(row, name),
            Event::Select { row, .. } if self.changing.is_none() && self.question.is_none() => {
                if let Some(id) = self.shown.rows.get(row).cloned() {
                    self.focus.chosen((0, Some(row)));
                    self.target = Some(id.clone());
                    self.error = None;
                    self.select(&id);
                }
            }
            _ => {}
        }
    }

    fn on_focus(&mut self, row: usize, name: String) {
        if !self.focus.came((0, Some(row))) {
            return;
        }
        let row = self.shown.rows.get(row).cloned();
        // The viewer has read the error, and goes on.
        if row != self.target {
            self.error = None;
        }
        self.target = row;
        self.ask(Request::Focused { index: None, name });
    }

    fn select(&mut self, row: &RowId) {
        match row {
            RowId::Account(account) => self.ask_about_account(account),
            RowId::AddAccount(server) => {
                let server = server.clone();
                self.change(Change::Switch, Request::AddAccount { server });
            }
            RowId::RemoveServer(server) => self.ask_to_remove_server(server),
            RowId::AddServer => self.ask(Request::AddServer),
        }
    }

    // ---- The host

    fn change(&mut self, change: Change, request: Request) {
        self.changing = Some(change);
        self.ask(request);
    }

    fn on_told(&mut self, told: Told) {
        match told {
            Told::Saved(saved) if self.changing.is_some() => self.saved_later = Some(*saved),
            Told::Saved(saved) => self.saved = *saved,
            Told::AccountsChanged { is_done } => {
                let change = self.changing.take();
                self.error = change.filter(|_| !is_done).map(Change::failure);
                if let Some(saved) = self.saved_later.take() {
                    self.saved = saved;
                }
            }
            Told::Confirmed => self.on_confirmed(),
            Told::Alternative => self.on_alternative(),
            Told::Dismissed => self.question = None,
            _ => {}
        }
    }

    fn draw(&mut self, draw: Draw) {
        self.steps.push(Step::Draw(draw));
    }

    fn ask(&mut self, request: Request) {
        self.steps.push(Step::Ask(request));
    }
}

impl Page for AccountsPage {
    type Drawn = settings_content::Event;
    type Draw = Draw;
    type Call = NoCall;

    fn step(&mut self, event: Event) -> Vec<Step> {
        match event {
            Event::Open { attach, .. } => self.open(*attach),
            Event::Close => self.close(),
            _ if !self.is_open => {}
            Event::Drawn { event, .. } => self.on_drawn(event),
            Event::Told(told) => self.on_told(told),
            Event::Answered { .. }
            | Event::HostFocus(_)
            | Event::Field(_)
            | Event::TimeUp { .. }
            | Event::Outdated => {}
        }
        if self.is_open {
            self.update();
        }
        std::mem::take(&mut self.steps)
    }

    /// The host knows whether the page behind still has a viewer. While it signs out there is no way back.
    fn leave(&mut self, key: Action) -> Option<Vec<Step>> {
        if key != Action::Back {
            return None;
        }
        let steps = match self.changing {
            Some(_) => Vec::new(),
            None => vec![Step::Ask(Request::GoBack)],
        };
        Some(steps)
    }

    fn describe(&self) -> String {
        format!(
            "accounts servers={} accounts={} focus={} question={} changing={} error={}",
            self.saved.entries.len(),
            self.saved.accounts.len(),
            self.target.as_ref().map_or("none", RowId::kind),
            self.question.as_ref().map_or("none", Question::name),
            self.changing.is_some(),
            self.error.is_some(),
        )
    }
}

#[cfg(test)]
mod tests;
