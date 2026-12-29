//! A page's text fields: which there are, what is in them, and which one the typing goes to. The editor in native/bale-ui
//! has the caret and the keyboard, and tells the page what comes of them ([`Event::Field`](crate::page::Event::Field)).

use serde::{Deserialize, Serialize};
use ui::text_entry::{Field, Notice};

use crate::host::Request;
use crate::page::Step;

/// What a page does with its fields.
#[derive(Debug, PartialEq)]
pub enum Change {
    /// The fields from now on, in the order in which the drawn page has their places. One that was there keeps its text.
    Define(Vec<Field>),
    /// Another text in a field. The page is not told of it.
    Text { id: String, text: Text },
    /// Typing goes to this field, or to none, which closes the keyboard unless the page opens it right after. That alone
    /// doesn't open it.
    Focus(Option<String>),
    /// Open the on-screen keyboard for the field that is typed in, or close it.
    Keyboard(bool),
}

/// What is in a field, or another text that can be a secret, such as a PIN: it doesn't show in a log.
#[derive(Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct Text(pub String);

impl std::fmt::Debug for Text {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("…")
    }
}

#[derive(Debug, Default)]
pub struct TextFields {
    fields: Vec<(Field, Text)>,
    /// The field that is typed in.
    active: Option<String>,
    is_keyboard_up: bool,
    is_keyboard_the_controllers: bool,
}

impl TextFields {
    /// The fields the page has now. A new one is empty.
    pub fn define<D, C>(&mut self, fields: Vec<Field>, steps: &mut Vec<Step<D, C>>) {
        if fields.iter().eq(self.fields.iter().map(|(field, _)| field)) {
            return;
        }
        let with_text = fields.iter().map(|field| {
            let text = Text(self.text(&field.spec.id).to_owned());
            (field.clone(), text)
        });
        self.fields = with_text.collect();
        steps.push(Step::Fields(Change::Define(fields)));
        if self.active_field().is_none() {
            self.active = None;
        }
    }

    /// What is in the field; nothing when there is no such field.
    pub fn text(&self, id: &str) -> &str {
        let field = self.fields.iter().find(|(field, _)| field.spec.id == id);
        field.map_or("", |(_, text)| &text.0)
    }

    /// The page's own text for a field.
    pub fn put<D, C>(&mut self, id: &str, text: &str, steps: &mut Vec<Step<D, C>>) {
        if !self.keep(id, text) {
            return;
        }
        steps.push(Step::Fields(Change::Text {
            id: id.to_owned(),
            text: Text(text.to_owned()),
        }));
        self.announce_text_of(id, steps);
    }

    /// Typing goes to this field from now on, or to none.
    pub fn focus<D, C>(&mut self, id: Option<&str>, steps: &mut Vec<Step<D, C>>) {
        if self.active.as_deref() == id {
            return;
        }
        self.active = id.map(str::to_owned);
        steps.push(Step::Fields(Change::Focus(self.active.clone())));
        steps.extend(self.announcement());
    }

    /// The id of the field that is typed in.
    pub fn active(&self) -> Option<&str> {
        self.active.as_deref()
    }

    /// Opens the keyboard for the field that is typed in, if that takes text now.
    pub fn open_keyboard<D, C>(&mut self, steps: &mut Vec<Step<D, C>>) {
        let spec = self.active_field().map(|(field, _)| &field.spec);
        if spec.is_some_and(|spec| spec.enabled && spec.opens) {
            steps.push(Step::Fields(Change::Keyboard(true)));
        }
    }

    pub fn close_keyboard<D, C>(&mut self, steps: &mut Vec<Step<D, C>>) {
        steps.push(Step::Fields(Change::Keyboard(false)));
    }

    pub fn is_keyboard_up(&self) -> bool {
        self.is_keyboard_up
    }

    /// The keyboard is up, and the controller opened it.
    pub fn is_keyboard_the_controllers(&self) -> bool {
        self.is_keyboard_up && self.is_keyboard_the_controllers
    }

    /// Takes note of what a field told. The page reads the same notice for what follows from it.
    pub fn hear<D, C>(&mut self, notice: &Notice, steps: &mut Vec<Step<D, C>>) {
        match notice {
            Notice::Text { id, text } => {
                if self.keep(id, text) {
                    self.announce_text_of(id, steps);
                }
            }
            Notice::Submit { .. } => {}
            Notice::Keyboard {
                shown,
                by_controller,
            } => {
                self.is_keyboard_up = *shown;
                self.is_keyboard_the_controllers = *by_controller;
            }
        }
    }

    /// A screen reader put this text in the field that is typed in: for the page it is as if it were typed. None: no field
    /// takes it.
    pub fn take_from_reader<D, C>(
        &mut self,
        text: String,
        steps: &mut Vec<Step<D, C>>,
    ) -> Option<Notice> {
        let (field, _) = self.active_field()?;
        let id = field.spec.enabled.then(|| field.spec.id.clone())?;
        self.put(&id, &text, steps);
        Some(Notice::Text { id, text })
    }

    /// The page leaves the screen, and its fields go with it.
    pub fn leave(&mut self) {
        *self = Self::default();
    }

    /// False: it was there already, or there is no such field.
    fn keep(&mut self, id: &str, text: &str) -> bool {
        let mut fields = self.fields.iter_mut();
        let field = fields.find(|(field, old)| field.spec.id == id && old.0 != text);
        field.map(|(_, old)| text.clone_into(&mut old.0)).is_some()
    }

    fn active_field(&self) -> Option<&(Field, Text)> {
        let active = self.active.as_deref()?;
        self.fields
            .iter()
            .find(|(field, _)| field.spec.id == active)
    }

    fn announce_text_of<D, C>(&self, id: &str, steps: &mut Vec<Step<D, C>>) {
        if self.active() == Some(id) {
            steps.extend(self.announcement());
        }
    }

    /// What a screen reader hears of the field that is typed in: never a password.
    fn announcement<D, C>(&self) -> Option<Step<D, C>> {
        let (field, text) = self.active_field()?;
        let is_password = field.spec.password;
        Some(Step::Ask(Request::FocusedField {
            name: field.placeholder.clone(),
            text: if is_password {
                String::new()
            } else {
                text.0.clone()
            },
            is_password,
            takes_text: field.spec.enabled,
        }))
    }
}

#[cfg(test)]
mod tests {
    use ui::text_entry::Spec;

    use super::*;

    type Steps = Vec<Step<(), ()>>;

    fn field(id: &str) -> Field {
        Field {
            spec: Spec {
                id: id.to_owned(),
                password: id == "password",
                ..Spec::default()
            },
            placeholder: format!("The {id}"),
            ..Field::default()
        }
    }

    fn two() -> TextFields {
        let mut fields = TextFields::default();
        fields.define(vec![field("name"), field("password")], &mut Steps::new());
        fields
    }

    fn typed(id: &str, text: &str) -> Notice {
        Notice::Text {
            id: id.to_owned(),
            text: text.to_owned(),
        }
    }

    fn said(name: &str, text: &str, is_password: bool, takes_text: bool) -> Step<(), ()> {
        Step::Ask(Request::FocusedField {
            name: name.to_owned(),
            text: text.to_owned(),
            is_password,
            takes_text,
        })
    }

    #[test]
    fn typing_goes_from_one_field_to_the_next() {
        let mut fields = two();
        let mut steps = Steps::new();
        fields.focus(Some("name"), &mut steps);
        let to = |id: &str| Step::Fields(Change::Focus(Some(id.to_owned())));
        assert_eq!(steps, [to("name"), said("The name", "", false, true)]);
        steps.clear();
        fields.hear(&typed("name", "Ann"), &mut steps);
        assert_eq!(steps, [said("The name", "Ann", false, true)]);
        assert_eq!(fields.text("name"), "Ann");
        steps.clear();
        fields.focus(Some("password"), &mut steps);
        assert_eq!(
            steps,
            [to("password"), said("The password", "", true, true)]
        );
        steps.clear();
        // Again is nothing new.
        fields.focus(Some("password"), &mut steps);
        assert!(steps.is_empty());
        fields.focus(None, &mut steps);
        assert_eq!(steps, [Step::Fields(Change::Focus(None))]);
        assert_eq!(fields.active(), None);
    }

    #[test]
    fn a_password_reaches_the_page_alone() {
        let mut fields = two();
        let mut steps = Steps::new();
        fields.focus(Some("password"), &mut steps);
        fields.hear(&typed("password", "secret"), &mut steps);
        fields.put("password", "another secret", &mut steps);
        assert_eq!(fields.text("password"), "another secret");
        for step in &steps {
            if let Step::Ask(request) = step {
                assert_eq!(
                    *request,
                    match said("The password", "", true, true) {
                        Step::Ask(expected) => expected,
                        _ => unreachable!(),
                    }
                );
            }
        }
        assert!(!format!("{steps:?} {fields:?}").contains("secret"));
    }

    #[test]
    fn the_pages_text_is_told_to_the_editor_once() {
        let mut fields = two();
        let mut steps = Steps::new();
        fields.put("name", "Ann", &mut steps);
        fields.put("name", "Ann", &mut steps);
        fields.put("nobody's", "Ann", &mut steps);
        let id = "name".to_owned();
        let text = Text("Ann".to_owned());
        assert_eq!(steps, [Step::Fields(Change::Text { id, text })]);
    }

    #[test]
    fn a_field_keeps_its_text_while_it_is_there() {
        let mut fields = two();
        let mut steps = Steps::new();
        fields.put("name", "Ann", &mut steps);
        fields.focus(Some("name"), &mut steps);
        steps.clear();
        fields.define(vec![field("name"), field("password")], &mut steps);
        assert!(steps.is_empty());
        let mut busy = field("name");
        busy.spec.enabled = false;
        fields.define(vec![busy.clone()], &mut steps);
        assert_eq!(steps, [Step::Fields(Change::Define(vec![busy]))]);
        assert_eq!(
            (fields.text("name"), fields.active()),
            ("Ann", Some("name"))
        );
        fields.define(Vec::new(), &mut steps);
        assert_eq!((fields.text("name"), fields.active()), ("", None));
    }

    #[test]
    fn the_keyboard_opens_for_a_field_that_takes_text() {
        let mut fields = two();
        let mut steps = Steps::new();
        fields.open_keyboard(&mut steps);
        assert!(steps.is_empty());
        fields.focus(Some("name"), &mut steps);
        steps.clear();
        fields.open_keyboard(&mut steps);
        assert_eq!(steps, [Step::Fields(Change::Keyboard(true))]);
        fields.hear(
            &Notice::Keyboard {
                shown: true,
                by_controller: true,
            },
            &mut steps,
        );
        assert!(fields.is_keyboard_up());
        fields.hear(
            &Notice::Keyboard {
                shown: false,
                by_controller: true,
            },
            &mut steps,
        );
        assert!(!fields.is_keyboard_up());
        let mut off = field("name");
        off.spec.enabled = false;
        let mut shut = field("name");
        shut.spec.opens = false;
        for field in [off, shut] {
            fields.define(vec![field], &mut steps);
            steps.clear();
            fields.open_keyboard(&mut steps);
            assert!(steps.is_empty());
        }
    }

    #[test]
    fn a_screen_readers_text_is_typed_text() {
        let mut fields = two();
        let mut steps = Steps::new();
        let put = |fields: &mut TextFields, steps: &mut Steps| {
            fields.take_from_reader("Bob".to_owned(), steps)
        };
        assert_eq!(put(&mut fields, &mut steps), None);
        fields.focus(Some("name"), &mut steps);
        assert_eq!(put(&mut fields, &mut steps), Some(typed("name", "Bob")));
        assert_eq!(fields.text("name"), "Bob");
        let mut off = field("name");
        off.spec.enabled = false;
        fields.define(vec![off], &mut steps);
        assert_eq!(put(&mut fields, &mut steps), None);
    }
}
