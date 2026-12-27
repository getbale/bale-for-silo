//! The controls of the sign-in pages, and which one has focus.

use bale_core::server_address::Scheme;

use super::{Draw, Screen, SignInPage};
use crate::host::Request;

/// The text fields' ids.
pub(super) const ADDRESS: &str = "server";
pub(super) const PORT: &str = "port";
pub(super) const USERNAME: &str = "username";
pub(super) const PASSWORD: &str = "password";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum At {
    #[default]
    Address,
    Connect,
    Advanced,
    Scheme(Scheme),
    Port,
    /// A server found on the network, by its place in the list.
    Nearby(usize),
    Username,
    Password,
    /// Show password.
    Reveal,
    NewCode,
    /// Sign in with a password.
    PasswordPage,
    SignIn,
    ChangeServer,
}

impl At {
    /// The text field it is.
    pub fn field(self) -> Option<&'static str> {
        match self {
            Self::Address => Some(ADDRESS),
            Self::Port => Some(PORT),
            Self::Username => Some(USERNAME),
            Self::Password => Some(PASSWORD),
            _ => None,
        }
    }
}

impl SignInPage {
    /// Where the drawn page has this control now.
    pub(super) fn place(&self, at: At) -> Option<(usize, usize)> {
        let mut items = self.places.iter().enumerate();
        items.find_map(|(item, controls)| {
            let index = controls.iter().position(|own| *own == at)?;
            Some((item, index))
        })
    }

    /// The focused control's place among the rows of controls, which the drawn page keeps whatever else is on the page.
    pub(super) fn focus_row(&self) -> Option<(usize, usize)> {
        let (item, index) = self.place(self.at)?;
        let rows = self.places[..item].iter();
        Some((rows.filter(|controls| !controls.is_empty()).count(), index))
    }

    pub(super) fn draw_focus(&mut self) {
        if let Some((item, index)) = self.place(self.at) {
            self.draw(Draw::Focus { item, index });
        }
    }

    pub(super) fn at_place(&self, item: usize, index: usize) -> Option<At> {
        self.places.get(item)?.get(index).copied()
    }

    /// The drawn page says that focus is there.
    pub(super) fn moved(&mut self, item: usize, index: usize, name: String) {
        let Some(at) = self.at_place(item, index) else {
            return;
        };
        self.at = at;
        self.follow_focus();
        // A field says itself what is in it.
        if at.field().is_none() {
            self.ask(Request::Focused { index: None, name });
        }
    }

    /// Typing goes to the field that has focus, while the page has the host's.
    pub(super) fn follow_focus(&mut self) {
        let field = self.at.field();
        let field = field.filter(|_| self.has_host_focus && self.place(self.at).is_some());
        self.fields.focus(field, &mut self.steps);
    }

    /// Draws the page as it is now, with focus on this control.
    pub(super) fn focus_at(&mut self, at: At) {
        self.at = at;
        self.show();
        self.draw_focus();
        self.follow_focus();
        self.ask(Request::FocusPage);
    }

    /// Where the page starts: at its first text field, else at its main button.
    pub(super) fn focus_start(&mut self) {
        self.focus_at(match self.screen {
            Screen::Address => At::Address,
            Screen::Password => At::Username,
            Screen::Code => self.main_button(),
        });
    }

    pub(super) fn main_button(&self) -> At {
        let login = self.login.as_ref();
        match self.screen {
            Screen::Address => At::Connect,
            Screen::Password => At::SignIn,
            Screen::Code if login.is_some_and(|login| login.new_code.is_some()) => At::NewCode,
            Screen::Code if login.is_some_and(|login| login.options.password_available) => {
                At::PasswordPage
            }
            Screen::Code => At::ChangeServer,
        }
    }
}
