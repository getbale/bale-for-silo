//! Change account (ui-pages.md B.2 item 10; TvChangeAccountViewModel.kt, TvChangeAccountScreen.kt): the servers on this
//! Xbox, and beside them the accounts of the one with focus. Choosing an account opens it, and Who's watching asks which
//! profile; one whose login is over signs in again first. It is the first page of all while no account is open and another
//! one has a login, and when Bale starts by asking who is watching and has several accounts.

mod rows;

use bale_core::region_formats::Grouping;
use bale_core::saved_servers::SavedServerState;
use ui::input::Action;
use ui::settings_content;

use self::rows::{Shown, Target};
use crate::accounts_page::NoCall;
use crate::drawn_focus::{DrawnFocus, Place};
use crate::host::{Attach, Request, Told};
use crate::page::{self, Page};
use crate::saved_accounts::{self, CANT_CHANGE};
use crate::settings_page::Draw;

pub type Event = page::Event<settings_content::Event, NoCall>;
pub type Step = page::Step<Draw, NoCall>;

pub const TITLE: &str = "Change account";

#[derive(Default)]
pub struct ChangeAccountPage {
    saved: SavedServerState,
    thousands: Grouping,
    shown: Shown,
    /// Where focus is, and comes back to after a sign-in; None: the page was never shown.
    target: Option<Target>,
    focus: DrawnFocus,
    /// The host opens another account.
    changing: bool,
    /// The host was asked to read how many profiles each account has: once for a page, not on every return to it.
    reads_counts: bool,
    can_go_back: bool,
    is_open: bool,
    steps: Vec<Step>,
}

impl ChangeAccountPage {
    fn open(&mut self, attach: Attach) {
        self.is_open = attach.current;
        self.ask(Request::Page {
            title: TITLE.to_owned(),
        });
        self.can_go_back = attach.can_go_back;
        self.ask(Request::BackButton {
            shown: self.can_go_back,
        });
        self.saved = attach.saved.unwrap_or_default();
        self.thousands = attach.thousands;
        self.changing = false;
        // The drawn page is a new one, with its focus on the first server.
        self.shown = Shown::default();
        self.focus = DrawnFocus::default();
        self.update();
        self.ask(Request::FocusPage);
        if !std::mem::replace(&mut self.reads_counts, true) {
            self.ask(Request::ReadProfileCounts);
        }
    }

    /// Draws what is new since the last event, and puts focus where it belongs.
    fn update(&mut self) {
        let shown = Shown::of(&self.saved, &self.thousands);
        if shown.content != self.shown.content {
            self.draw(Draw::Content(shown.content.clone()));
        }
        self.shown = shown;
        let kept = self.target.take();
        let kept = kept.and_then(|target| self.shown.place(&target));
        let place = kept.unwrap_or_else(|| self.shown.entry());
        self.target = self.shown.target(place);
        if self.focus.put(place) {
            let (category, row) = place;
            self.draw(Draw::Focus { category, row });
        }
    }

    // ---- The drawn page's events

    fn on_drawn(&mut self, event: settings_content::Event) {
        use settings_content::Event;
        match event {
            Event::CategoryFocus { index, name } => self.on_focus((index, None), name),
            Event::RowFocus {
                category,
                row,
                name,
            } => self.on_focus((category, Some(row)), name),
            Event::Select { category, row } => self.select((category, Some(row))),
            Event::SelectCategory { category } => self.select((category, None)),
            _ => {}
        }
    }

    fn on_focus(&mut self, place: Place, name: String) {
        if !self.focus.came(place) {
            return;
        }
        self.target = self.shown.target(place);
        self.ask(Request::Focused { index: None, name });
    }

    fn select(&mut self, place: Place) {
        let Some(target) = self.shown.target(place).filter(|_| !self.changing) else {
            return;
        };
        self.focus.chosen(place);
        self.target = Some(target.clone());
        match target {
            Target::Account(account) => {
                let is_over = saved_accounts::account(&self.saved, &account)
                    .is_some_and(|account| account.needs_sign_in);
                self.change(if is_over {
                    Request::SignInAgain { account }
                } else {
                    Request::OpenAccount { account }
                });
            }
            Target::AddAccount(server) => self.change(Request::AddAccount { server }),
            // What is open stays open until the new server is there.
            Target::AddServer => self.ask(Request::AddServer),
            Target::Server(_) => {}
        }
    }

    // ---- The host

    fn change(&mut self, request: Request) {
        self.changing = true;
        self.ask(request);
    }

    fn on_told(&mut self, told: Told) {
        match told {
            Told::Saved(saved) => self.saved = *saved,
            Told::AccountsChanged { is_done } => {
                self.changing = false;
                if !is_done {
                    self.ask(Request::Notice { text: CANT_CHANGE });
                }
            }
            Told::Entered | Told::RestoreFocus => self.ask(Request::FocusPage),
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

impl Page for ChangeAccountPage {
    type Drawn = settings_content::Event;
    type Draw = Draw;
    type Call = NoCall;

    fn own_bar(&self) -> Option<bool> {
        Some(false)
    }

    fn step(&mut self, event: Event) -> Vec<Step> {
        match event {
            Event::Open { attach, .. } => self.open(*attach),
            Event::Close => self.is_open = false,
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

    /// Back leads to the page behind from an account too. Without one it first goes to the servers (Roku's), as the drawn
    /// page does it.
    fn takes_back(&self) -> bool {
        self.can_go_back
    }

    fn key_beside(&mut self, key: Action) -> Option<Vec<Step>> {
        (key == Action::Back).then(|| vec![Step::Ask(Request::GoBack)])
    }

    /// Up has the bar's Back, and without a page behind nothing.
    fn leave(&mut self, key: Action) -> Option<Vec<Step>> {
        (key == Action::Back).then(|| vec![Step::Ask(Request::LeaveApp)])
    }

    fn describe(&self) -> String {
        format!(
            "change-account servers={} accounts={} focus={} changing={} root={}",
            self.saved.entries.len(),
            self.saved.accounts.len(),
            self.target.as_ref().map_or("none", Target::kind),
            self.changing,
            !self.can_go_back,
        )
    }
}

#[cfg(test)]
mod tests;
