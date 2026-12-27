//! What the drawn page gets, and where its controls are.

use bale_core::profile_form::rating_caption;
use ui::icon::Icon;
use ui::signin_content::{Button, Content, Gap, Item, Placed, Side, Width};
use ui::text_entry::{Caret, Field, Kind, Scope, Spec};

use super::choices::ANY_RATING;
use super::{At, Busy, Draw, NAME, Over, ProfileEditorPage, Step};
use crate::profile_faces::initial;

/// The name's placeholder, and what a screen reader calls its field.
const NAME_HINT: &str = "Name";
/// In UTF-16 units.
const LONGEST_NAME: usize = 200;

/// The items: the title, the name, the rows, the buttons, and the side's button after them.
const NAME_ITEM: usize = 1;
const FIRST_ROW: usize = 2;
const ROWS: [At; 4] = [At::Pin, At::Kids, At::Rating, At::Libraries];
const BUTTONS: usize = FIRST_ROW + ROWS.len();
const SIDE: usize = BUTTONS + 1;

fn placed(item: Item, gap: Gap) -> Placed {
    // Up and Down land on a row's first control.
    let is_control = !matches!(item, Item::Title(_));
    Placed {
        item,
        gap,
        entry: is_control.then_some(0),
    }
}

fn on_off(is_on: bool) -> String {
    if is_on { "On" } else { "Off" }.to_owned()
}

impl ProfileEditorPage {
    pub(super) fn title(&self) -> &'static str {
        match self.is_editing() {
            true => "Edit profile",
            false => "New profile",
        }
    }

    pub(super) fn show(&mut self) {
        self.define_field();
        let content = self.content();
        self.draw(Draw::Content(Box::new(content)));
        let key = self.picture.as_ref().map(|picture| picture.url());
        if key != self.shown_picture.as_deref() {
            self.shown_picture = key.map(str::to_owned);
            if let Some(key) = self.shown_picture.clone() {
                let picture = vec![(key, self.picture.clone())];
                self.steps.push(Step::Pictures(picture));
            }
        }
    }

    pub(super) fn define_field(&mut self) {
        let is_enabled = !self.is_loading;
        let name = Field {
            spec: Spec {
                id: NAME.to_owned(),
                scope: Scope::Text,
                limit: LONGEST_NAME,
                caret: Caret::WithKeyboard,
                enabled: is_enabled,
                opens: is_enabled && self.busy.is_none(),
                ..Spec::default()
            },
            kind: Kind::Pill,
            icon: Some(Icon::User),
            placeholder: NAME_HINT.to_owned(),
        };
        self.fields.define(vec![name], &mut self.steps);
    }

    fn content(&self) -> Content {
        let field = Item::Field {
            name: NAME_HINT.to_owned(),
            width: Width::Column,
            button: None,
        };
        let mut items = vec![
            placed(Item::Title(self.title().to_owned()), Gap::None),
            placed(field, Gap::L),
        ];
        items.extend(ROWS.map(|at| placed(self.row(at), Gap::S)));
        items.push(placed(Item::Buttons(self.buttons()), Gap::L));
        Content {
            items,
            side: Some(self.side()),
            description: self.description(),
            loading: self.is_loading,
            ..Content::default()
        }
    }

    fn row(&self, at: At) -> Item {
        let access = &self.form.access;
        let (name, value) = match at {
            At::Pin => ("PIN", on_off(self.form.has_pin())),
            At::Kids => ("Kids profile", on_off(access.is_child())),
            At::Rating => (
                "Maximum rating",
                access.rating().unwrap_or(ANY_RATING).to_owned(),
            ),
            _ => ("Libraries", self.allowed_libraries()),
        };
        Item::Row {
            name: name.to_owned(),
            value,
            // The others open something.
            chevron: at != At::Kids,
        }
    }

    fn allowed_libraries(&self) -> String {
        let access = &self.form.access;
        match &self.libraries {
            _ if self.libraries_error.is_some() && self.reading_libraries.is_none() => {
                "Try again".to_owned()
            }
            None => "Loading…".to_owned(),
            Some(_) if access.has_all_libraries() => "All".to_owned(),
            Some(libraries) => {
                let all = &libraries.shown;
                let allowed = all.iter().filter(|(id, _)| access.allows(id)).count();
                format!("{allowed} of {}", all.len())
            }
        }
    }

    /// The buttons under the rows. Save waits for a name.
    fn buttons(&self) -> Vec<Button> {
        let save = match (self.busy, self.is_editing()) {
            (Some(Busy::Saving), _) => "Saving…",
            (_, true) => "Save",
            (_, false) => "Create profile",
        };
        let save = Button {
            label: save.to_owned(),
            ready: self.form.has_name(),
            destructive: false,
        };
        let delete = self.can_delete().then(|| Button {
            label: "Delete profile".to_owned(),
            ready: true,
            destructive: true,
        });
        std::iter::once(save).chain(delete).collect()
    }

    fn side(&self) -> Side {
        let name = &self.form.name;
        let has_name = self.form.has_name();
        Side {
            tint: self.form.tint(),
            initial: match has_name {
                true => initial(name),
                false => String::new(),
            },
            picture: self
                .picture
                .as_ref()
                .map(|picture| picture.url().to_owned()),
            name: match has_name {
                true => name.clone(),
                false => NAME_HINT.to_owned(),
            },
            button: "Change picture".to_owned(),
            placeholder: !has_name,
        }
    }

    /// Of the focused row; true: an error, which takes its place.
    fn description(&self) -> Option<(String, bool)> {
        if let Some(error) = &self.error {
            return Some((error.clone(), true));
        }
        let text = match self.at {
            At::Pin => "Asks for a 4-digit PIN before this profile opens.".to_owned(),
            At::Kids => "Limits this profile to kid-friendly ratings and the libraries you choose."
                .to_owned(),
            At::Rating => rating_caption(self.form.access.rating()),
            At::Libraries => self.about_libraries(),
            _ => return None,
        };
        Some((text, false))
    }

    fn about_libraries(&self) -> String {
        let has_none = |all: &bale_core::household::Libraries| all.shown.is_empty();
        match &self.libraries_error {
            Some(error) => error.clone(),
            None if self.libraries.as_ref().is_some_and(has_none) => {
                "No libraries are available to assign.".to_owned()
            }
            None => "Choose which libraries this profile can watch.".to_owned(),
        }
    }

    // ---- Where the controls are

    pub(super) fn place(&self, at: At) -> (usize, usize) {
        match at {
            At::Name => (NAME_ITEM, 0),
            At::Save => (BUTTONS, 0),
            At::Delete => (BUTTONS, 1),
            At::ChangePicture => (SIDE, 0),
            _ => {
                let row = ROWS.iter().position(|row| *row == at);
                (FIRST_ROW + row.unwrap_or_default(), 0)
            }
        }
    }

    pub(super) fn at_place(&self, item: usize, index: usize) -> Option<At> {
        match (item, index) {
            (NAME_ITEM, _) => Some(At::Name),
            (BUTTONS, 0) => Some(At::Save),
            (BUTTONS, 1) => self.can_delete().then_some(At::Delete),
            (SIDE, _) => Some(At::ChangePicture),
            (item, _) => ROWS.get(item.checked_sub(FIRST_ROW)?).copied(),
        }
    }

    pub(super) fn description_for_debugging(&self) -> String {
        let over = match self.over {
            Over::Nothing => "",
            Over::Choice(_) => " choices",
            Over::NewPin => " pin",
            Over::Question => " question",
            Over::Renewal(_) => " primary-pin",
        };
        let state = match self.busy {
            _ if self.is_loading => " loading",
            Some(Busy::Saving) => " saving",
            Some(Busy::Deleting) => " deleting",
            None => "",
        };
        format!(
            "profile-editor{} {} focus={:?}{state}{over}{}",
            if self.start.is_sample { " sample" } else { "" },
            if self.is_editing() { "edit" } else { "new" },
            self.at,
            if self.error.is_some() { " error" } else { "" },
        )
    }
}
