//! What the drawn page gets, and what stands in its place while there is nothing to draw.

use bale_core::household::Member;
use ui::icon::Icon;
use ui::profiles_content::{Button, Content, Tile};

use super::{Action, ProfilesPage, Step, TITLE, Waits};
use crate::host::{Cover, Request};
use crate::profile_faces::{initial, picture_key};

const ADD: &str = "Add profile";

#[derive(Clone, Debug, PartialEq)]
pub enum Draw {
    Content(Content),
    /// Focus on this tile.
    Focus(usize),
    /// Focus on this button. `tile`: the one that Up goes to.
    FocusButton {
        button: usize,
        tile: Option<usize>,
    },
}

impl Action {
    fn button(self) -> Button {
        let (label, icon) = match self {
            Self::Manage => ("Manage profiles", Icon::Pencil),
            Self::ChangeAccount => ("Change account", Icon::ArrowLeftRight),
            Self::SignOut => ("Sign out", Icon::LogOut),
            Self::Done => ("Done", Icon::Check),
        };
        Button {
            label: label.to_owned(),
            icon: Some(icon),
        }
    }
}

fn tile(member: &Member, is_managed: bool) -> Tile {
    let name = member.name();
    let notes = [
        (member.has_pin(), "PIN protected"),
        (member.is_child(), "Kids profile"),
        (is_managed, "Edit"),
    ];
    let mut spoken = name.to_owned();
    for (_, note) in notes.iter().filter(|(counts, _)| *counts) {
        spoken.push_str(", ");
        spoken.push_str(note);
    }
    Tile {
        name: name.to_owned(),
        initial: initial(name),
        tint: Some(bale_core::avatar_presets::tile_tint(
            member.profile.id.as_deref().unwrap_or_default(),
        )),
        picture: picture_key(member),
        locked: member.has_pin(),
        add: false,
        badge: is_managed,
        spoken,
    }
}

fn add_tile() -> Tile {
    Tile {
        name: ADD.to_owned(),
        spoken: ADD.to_owned(),
        add: true,
        ..Tile::default()
    }
}

impl ProfilesPage {
    /// Profiles that are there stay while they are read again, and when that fails (TvProfileSelectionScreen.kt).
    fn cover_now(&self) -> Cover {
        if !self.tiles.is_empty() {
            Cover::None
        } else if self.reading.is_some() {
            Cover::Start
        } else if self.error.is_some() {
            Cover::Error
        } else {
            // An account without profiles.
            Cover::None
        }
    }

    pub(super) fn is_covered(&self) -> bool {
        self.cover != Some(Cover::None)
    }

    pub(super) fn show(&mut self) {
        let is_managed = self.household.is_managed();
        if self.has_back_button.replace(is_managed) != Some(is_managed) {
            self.ask(Request::BackButton { shown: is_managed });
        }
        let cover = self.cover_now();
        if self.cover.replace(cover) != Some(cover) {
            let text = self.error.clone().filter(|_| cover == Cover::Error);
            self.ask(Request::Cover { cover, text });
        }
        if cover == Cover::None {
            let content = self.content(is_managed);
            self.steps.push(Step::Draw(Draw::Content(content)));
        }
    }

    fn content(&self, is_managed: bool) -> Content {
        let account = self.last_viewer.account.as_deref();
        let account = match self.start.is_sample {
            true => Some("Preview household"),
            false => account.filter(|account| !account.is_empty()),
        };
        let (title, subtitle) = match (is_managed, account) {
            (true, _) => (
                "Manage profiles",
                "Choose a profile to change it.".to_owned(),
            ),
            (false, Some(account)) => (TITLE, format!("Signed in as {account}")),
            (false, None) => (TITLE, String::new()),
        };
        let tiles = self.tiles.iter().map(|member| match member {
            Some(member) => tile(member, is_managed),
            None => add_tile(),
        });
        Content {
            title: title.to_owned(),
            subtitle,
            subtitle_secondary: is_managed,
            error: self.error.clone().unwrap_or_default(),
            tiles: tiles.collect(),
            buttons: self.actions.iter().map(|action| action.button()).collect(),
        }
    }

    /// Puts focus where it was last, unless the host asks something over the page.
    pub(super) fn focus(&mut self) {
        if self.is_covered() || !matches!(self.waits, Waits::Nothing | Waits::Asking) {
            return;
        }
        let draw = if self.is_on_buttons || self.tiles.is_empty() {
            let mut actions = self.actions.iter();
            let button = actions.position(|action| Some(*action) == self.last_action);
            Draw::FocusButton {
                button: button.unwrap_or_default(),
                tile: (!self.tiles.is_empty()).then_some(self.last_tile),
            }
        } else {
            Draw::Focus(self.last_tile)
        };
        self.steps.push(Step::Draw(draw));
        self.ask(Request::FocusPage);
    }

    pub(super) fn want(&mut self, keys: Vec<String>) {
        let members = self.tiles.iter().flatten();
        let pictures: Vec<_> = members
            .filter_map(|member| member.picture.clone())
            .collect();
        let known = |key: &str| {
            pictures
                .iter()
                .find(|picture| picture.url() == key)
                .cloned()
        };
        let wanted = keys.into_iter().map(|key| {
            let address = known(&key);
            (key, address)
        });
        self.steps.push(Step::Pictures(wanted.collect()));
    }

    pub(super) fn description(&self) -> String {
        let state = match self.cover {
            None | Some(Cover::Start) => "loading".to_owned(),
            Some(Cover::Error) => format!("error:{}", self.error.as_deref().unwrap_or_default()),
            Some(Cover::None) => format!("{} tiles", self.tiles.len()),
        };
        let focus = match self.is_on_buttons {
            true => "buttons".to_owned(),
            false => format!("tile {}", self.last_tile),
        };
        let waits = match self.waits {
            Waits::Nothing => "",
            Waits::Pad(_) => " pin",
            Waits::Offer { .. } => " offer",
            Waits::Leaving => " leaving",
            Waits::Asking => " asking",
        };
        format!(
            "profiles{} managing={} {state} focus={focus}{waits}",
            if self.start.is_sample { " sample" } else { "" },
            self.household.is_managed(),
        )
    }
}
