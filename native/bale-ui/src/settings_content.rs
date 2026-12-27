//! What Settings and the pages drawn like it show and tell their host, without a call of Windows: `win/settings.rs` draws
//! it. Settings' logic (native/bale-app) makes it, and the C functions for the pages that are still C#.

use crate::settings::Look;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub label: String,
    pub value: String,
    /// Opens a panel: the › after the value.
    pub chevron: bool,
    pub destructive: bool,
    pub locked: bool,
    /// For the focused row: what it does, or on a locked row what unlocks it.
    pub description: String,
    /// Change account's row instead of a Settings row: the value is its caption ("N profiles", "Sign in again").
    pub account: Option<Account>,
}

/// An account row's marks (ui-pages.md B.2 item 10, Change account).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Account {
    /// The username's initial in the circle; None draws `plus` ("Add an account").
    pub initial: Option<String>,
    /// The open account: the check.
    pub current: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Line {
    /// A group's small header (shown upper case).
    Header(String),
    Row(Row),
    /// A row's result under it (a speed test's line, an error), wrapping.
    Result(String),
    /// The subtitle sample line (Subtitles › Look).
    Sample(String, Option<Look>),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Category {
    pub label: String,
    /// A `plus` before the label (Change account's "Add a server").
    pub plus: bool,
    pub lines: Vec<Line>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Content {
    pub title: String,
    /// One column, no category list (Settings › Accounts, ui-pages.md B.2 item 8): the title on the grid pages'
    /// title line, the rows from their first line, 60 % of the content wide; Left does nothing and Up from the first
    /// row leaves.
    pub single: bool,
    /// Change account (ui-pages.md B.2 item 10): servers as the categories, their accounts as the rows; Up from a
    /// first row leaves, Select on a server with no rows is a choice, Right enters the open account.
    pub accounts: bool,
    pub categories: Vec<Category>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// An option of the choice panel was chosen: it closed; store it.
    Chosen { index: usize },
    /// Focus moved to an option of the choice panel.
    ChoiceFocus { index: usize, name: String },
    /// Back closed the choice panel with nothing changed.
    ChoiceClosed,
    /// Focus moved to an accent swatch named so.
    AccentFocus { name: String },
    /// A strip swatch was chosen (the chooser closed): store it.
    AccentChosen { index: usize },
    /// A custom colour was chosen (the panel and the chooser closed): store it.
    AccentCustom { index: usize },
    /// Back closed the accent chooser with nothing changed.
    AccentClosed,
    /// A row was chosen.
    Select { category: usize, row: usize },
    /// A category with no rows was chosen (Change account's "Add a server").
    SelectCategory { category: usize },
    /// Focus moved to a category.
    CategoryFocus { index: usize, name: String },
    /// Focus moved to a row.
    RowFocus {
        category: usize,
        row: usize,
        name: String,
    },
}

/// What a choice panel shows (ui-pages.md B.2 item 8, PM-Settings-2).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChoiceData {
    pub title: String,
    pub hint: String,
    pub options: Vec<String>,
    /// The current value's option, if any: it has the check, and focus starts on it.
    pub selected: Option<usize>,
    /// Checked indices for a checklist; selecting a row leaves the panel open.
    pub checks: Option<Vec<usize>>,
    /// A subtitle look picker's preview for each option (empty: no preview), shown above the options for the focused
    /// one.
    pub previews: Vec<Look>,
    /// The preview's text.
    pub sample: String,
}

impl ChoiceData {
    /// The option has the check.
    pub fn checked(&self, index: usize) -> bool {
        self.checks
            .as_ref()
            .map_or(self.selected == Some(index), |checks| {
                checks.contains(&index)
            })
    }
}

/// A swatch's paint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Paint {
    /// Server: the neutral gradient and the reset icon.
    Server,
    Color(u32),
    /// Custom: the hue wheel.
    Wheel,
}

/// What the chooser shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AccentData {
    /// The line over the strip ("Accent colour").
    pub title: String,
    /// The strip's swatches: paint, and the name the line under them shows for it.
    pub swatches: Vec<(Paint, String)>,
    pub selected: usize,
    /// The custom panel: its title, hint, the colours by hue then shade, their hex names, the stored one, where focus
    /// starts, and the shades per hue.
    pub custom_title: String,
    pub custom_hint: String,
    pub custom: Vec<(u32, String)>,
    pub custom_selected: Option<usize>,
    pub custom_focus: usize,
    pub shades: usize,
    /// PM-Settings-3: the sample's colour for each strip swatch and each custom colour (the page gradient's centre
    /// that accent would give, ui-tokens §2.2); empty or 0 draws no sample.
    pub samples: Vec<u32>,
    pub custom_samples: Vec<u32>,
}
