//! What a text field is and what it tells, without a call of Windows: `win/entry.rs` edits the text, `win/fields.rs` draws
//! the fields, and the page that has them (native/bale-app) says which there are.

use crate::icon::Icon;

/// What kind of text a field takes: the on-screen keyboard's layout (XAML's `InputScope`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Scope {
    #[default]
    Text,
    Search,
    Url,
    /// A person's name or a username (XAML `PersonalFullName`).
    Name,
    Number,
    Password,
}

impl Scope {
    pub fn parse(name: &str) -> Self {
        match name {
            "search" => Self::Search,
            "url" => Self::Url,
            "name" => Self::Name,
            "number" => Self::Number,
            "password" => Self::Password,
            _ => Self::Text,
        }
    }
}

/// When Left and Right move the caret; otherwise they are the page's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Caret {
    /// Always, but at the text's edge (Search: Right at the end goes on to Clear).
    #[default]
    Always,
    /// Only while the on-screen keyboard is up (the sign-in fields: the page moves otherwise).
    WithKeyboard,
}

impl Caret {
    pub fn parse(name: &str) -> Self {
        if name == "keyboard" {
            Self::WithKeyboard
        } else {
            Self::Always
        }
    }
}

/// How a field takes text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spec {
    pub id: String,
    pub scope: Scope,
    /// The text shows as dots, and never leaves but to the page.
    pub password: bool,
    /// A password shown as its text (the show-password button).
    pub revealed: bool,
    /// The longest text, in UTF-16 units.
    pub limit: usize,
    pub caret: Caret,
    /// A disabled field takes no text and no keyboard.
    pub enabled: bool,
    /// Select and Enter open the on-screen keyboard (sign-in: not while connecting).
    pub opens: bool,
}

impl Default for Spec {
    fn default() -> Self {
        Self {
            id: String::new(),
            scope: Scope::Text,
            password: false,
            revealed: false,
            limit: crate::edit::LONGEST,
            caret: Caret::Always,
            enabled: true,
            opens: true,
        }
    }
}

/// Which field look.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    /// Sign-in and profile pages: rest fill, white when focused with the focus ring.
    #[default]
    Pill,
    /// Search: a hairline at rest, dark with a bright line when focused.
    Search,
}

/// A text field of a page. Where it lies is the drawn page's to know.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Field {
    pub spec: Spec,
    pub kind: Kind,
    pub icon: Option<Icon>,
    /// What an empty field shows.
    pub placeholder: String,
}

/// What a field tells its page, on the UI thread after the call that caused it.
#[derive(Clone, PartialEq, Eq)]
pub enum Notice {
    /// The field's text changed: all of it (a password too: the page signs in with it).
    Text { id: String, text: String },
    /// The keyboard's done key, or Enter while it is up.
    Submit { id: String },
    /// The on-screen keyboard showed or hid.
    Keyboard { shown: bool },
}

/// Without the text, which can be a password.
impl std::fmt::Debug for Notice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Text { id, .. } => write!(f, "Text({id})"),
            Self::Submit { id } => write!(f, "Submit({id})"),
            Self::Keyboard { shown } => write!(f, "Keyboard({shown})"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scopes_and_carets_read_their_names() {
        assert_eq!(Scope::parse("url"), Scope::Url);
        assert_eq!(Scope::parse("password"), Scope::Password);
        assert_eq!(Scope::parse("anything"), Scope::Text);
        assert_eq!(Caret::parse("keyboard"), Caret::WithKeyboard);
        assert_eq!(Caret::parse("always"), Caret::Always);
    }

    #[test]
    fn what_was_typed_is_not_for_a_log() {
        let notice = Notice::Text {
            id: "password".to_owned(),
            text: "secret".to_owned(),
        };
        assert_eq!(format!("{notice:?}"), "Text(password)");
    }
}
