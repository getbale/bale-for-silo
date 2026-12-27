//! The rows that open choices: the PIN, the highest rating, the libraries.

use bale_core::profile_form::rating_options;
use ui::settings_content::ChoiceData;

use super::{At, Draw, Over, ProfileEditorPage};
use crate::host::{Request, Viewer};
use crate::text_fields::Text;

/// What a choice with one answer says of itself, as in Settings.
const ONE: &str = "Back closes without a change";
const SEVERAL: &str = "Press Back when you're done";
/// No limit.
pub(super) const ANY_RATING: &str = "Any";

/// The choices that are open.
pub(super) enum Choice {
    /// Another PIN, or none.
    Pin,
    Rating(Vec<Option<String>>),
    /// All of them, and each one: it stays open.
    Libraries,
}

fn choice<S: Into<String>>(
    title: &str,
    hint: &str,
    options: impl IntoIterator<Item = S>,
    selected: Option<usize>,
) -> ChoiceData {
    ChoiceData {
        title: title.to_owned(),
        hint: hint.to_owned(),
        options: options.into_iter().map(Into::into).collect(),
        selected,
        ..ChoiceData::default()
    }
}

impl ProfileEditorPage {
    fn open_choice(&mut self, choice: Choice, data: ChoiceData) {
        self.over = Over::Choice(choice);
        self.draw(Draw::OpenChoice(data));
    }

    pub(super) fn close_choice(&mut self) {
        self.over = Over::Nothing;
        self.draw(Draw::CloseChoice);
        self.show();
    }

    pub(super) fn choose_pin(&mut self) {
        if self.form.has_pin() {
            let options = ["Change PIN", "Remove PIN"];
            self.open_choice(Choice::Pin, choice("PIN", ONE, options, None));
        } else {
            self.open_pad();
        }
    }

    fn open_pad(&mut self) {
        self.over = Over::NewPin;
        let profile = Viewer {
            id: self.form.id().unwrap_or_default().to_owned(),
            name: self.form.name.clone(),
            picture: self.form.picture().map(|picture| picture.url().to_owned()),
        };
        self.ask(Request::AskPin {
            title: "Choose a PIN",
            profile,
        });
    }

    /// The new PIN is entered. It is sent with the rest.
    pub(super) fn set_pin(&mut self, digits: &Text) {
        self.form.set_pin(&digits.0);
        self.error = None;
        self.ask(Request::ClosePin);
        self.focus_at(At::Pin);
    }

    pub(super) fn choose_rating(&mut self) {
        let current = self.form.access.rating();
        let options = rating_options(current);
        let selected = options
            .iter()
            .position(|option| option.as_deref() == current);
        let names = options
            .iter()
            .map(|option| option.as_deref().unwrap_or(ANY_RATING));
        let data = choice("Maximum rating", ONE, names, selected);
        self.open_choice(Choice::Rating(options), data);
    }

    pub(super) fn choose_libraries(&mut self) {
        let Some(libraries) = &self.libraries else {
            // They are on their way, or this tries again.
            self.read_libraries();
            return;
        };
        let names = libraries.shown.iter().map(|(_, name)| name.as_str());
        let checks = self.checked_libraries();
        let mut data = choice(
            "Libraries",
            SEVERAL,
            std::iter::once("All libraries").chain(names),
            checks.first().copied(),
        );
        data.checks = Some(checks);
        self.open_choice(Choice::Libraries, data);
    }

    /// Among the choices, where the first one is all of them.
    fn checked_libraries(&self) -> Vec<usize> {
        let access = &self.form.access;
        if access.has_all_libraries() {
            return vec![0];
        }
        let shown = self.libraries.iter().flat_map(|all| &all.shown);
        let allowed = (1..).zip(shown).filter(|(_, (id, _))| access.allows(id));
        allowed.map(|(index, _)| index).collect()
    }

    /// The viewer chose this one.
    pub(super) fn chosen(&mut self, index: usize) {
        let Over::Choice(choice) = &self.over else {
            return;
        };
        match choice {
            Choice::Pin => {
                self.close_choice();
                if index == 0 {
                    self.open_pad();
                    return;
                }
                self.form.remove_pin();
            }
            Choice::Rating(options) => {
                let Some(rating) = options.get(index).cloned() else {
                    return;
                };
                self.close_choice();
                self.form.access.set_rating(rating);
            }
            Choice::Libraries => {
                self.toggle_library(index);
                let checks = self.checked_libraries();
                self.draw(Draw::Check(checks));
            }
        }
        self.error = None;
        self.show();
    }

    fn toggle_library(&mut self, index: usize) {
        let access = &mut self.form.access;
        let Some(index) = index.checked_sub(1) else {
            access.allow_all_libraries();
            return;
        };
        let library = self.libraries.as_ref().and_then(|all| all.shown.get(index));
        if let Some((id, _)) = library {
            access.toggle_library(id);
        }
    }
}
