//! What the Calendar shows and tells its host, without a call of Windows: `win/calendar.rs` draws it with its day
//! (`win/calendar_day.rs`) and its month picker (`win/calendar_picker.rs`), and the page's logic (native/bale-app) makes it.

use crate::calendar::{At, PickerFocus, PickerLevel, PickerMetrics};
use crate::card_art::CardArt;
use crate::card_press::CardPress;
use crate::input::Action;
use crate::layout::Shade;

// ---- The header and the strip of days

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Day {
    pub weekday: String,
    pub number: String,
    /// The day has releases under the current filter: its number in accent text.
    pub release: bool,
    pub today: bool,
    /// The fade of the outer slots (CalendarDayViewState.Strip).
    pub opacity: f32,
    /// What Narrator says (the full date).
    pub name: String,
}

/// The places as the host's layout has them, in epx.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Places {
    /// The button line: left, top, right; the widest a button may be; the pill height.
    pub line: (f32, f32, f32),
    pub max_button: f32,
    pub pill: f32,
    /// The strip's left and top, a day pill's width and height, and the gap between pills.
    pub strip: (f32, f32),
    pub day: (f32, f32),
    pub gap: f32,
    /// The today bar: width, height, its bottom above the pill's bottom.
    pub today: (f32, f32, f32),
    /// The filter's ▾: width, height and how far down it sits from the centre.
    pub caret: (f32, f32, f32),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Content {
    pub month: String,
    pub filter: String,
    pub days: Vec<Day>,
    /// The accent text the release days' numbers take.
    pub release_ink: u32,
    pub places: Places,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// The month button or the filter was chosen, with its rect at rest (epx from the page's top left; zeros when it
    /// isn't drawn), for what opens from it.
    Chosen(At, [f32; 4]),
    Step(i32),
    Enter,
    /// Focus moved: where, the focused card (or -1), its name.
    Focus(At, i32, String),
    /// A release was opened: its index and id.
    Open(usize, String),
    Retry,
    /// The pictures wanted, by their keys.
    Want(Vec<String>),
    /// A key while the month picker is open.
    Picker(PickerInput),
    /// The month picker can't be drawn.
    PickerFailed,
    /// Select or Menu on a card, as it is pressed: only for a page that times them itself.
    Press(CardPress),
}

/// What a key means to the month picker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickerInput {
    /// A direction.
    Move(Action),
    /// A page back (-1) or on (1).
    Page(i32),
    Choose,
    Back,
}

// ---- The selected day

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Release {
    pub id: String,
    pub title: String,
    /// "S03E05 · 9:00 PM", a movie's release kind.
    pub caption: String,
    pub name: String,
    pub art: CardArt,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Body {
    #[default]
    Loading,
    /// "Nothing scheduled for {date}.": the text before the date, the date (primary, 600), the text after.
    Empty(String, String, String),
    /// The message and Retry's label.
    Error(String, String),
    Cards(Vec<Release>),
}

/// The places as the host's layout has them, in epx.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DayPlaces {
    /// The first row's art top, the columns' lefts, the card's width, height and corner, the row pitch.
    pub top: f32,
    pub lefts: Vec<f32>,
    pub card: (f32, f32, f32),
    pub pitch: f32,
    /// The empty and error states' area (its top and bottom), centred in it; the empty icon's size.
    pub area: (f32, f32),
    pub icon: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DayContent {
    /// The day shown: another day starts at its first card, unscrolled.
    pub key: String,
    pub body: Body,
    pub places: DayPlaces,
}

// ---- The month picker

#[derive(Clone, Debug, PartialEq)]
pub struct PickerCell {
    pub label: String,
    pub opacity: f32,
    pub today: bool,
    pub origin: bool,
    pub release: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Picker {
    pub level: PickerLevel,
    pub focus: PickerFocus,
    pub titles: Vec<String>,
    pub decade: String,
    pub today: String,
    pub weekdays: Vec<String>,
    pub cells: Vec<PickerCell>,
    pub release_ink: u32,
    pub metrics: PickerMetrics,
    pub left: f32,
    pub top: f32,
    pub radius: f32,
    pub divider: f32,
    pub shadow: Shade,
    pub scrim: f32,
    pub origin_opacity: f32,
}

impl Picker {
    pub fn focused_name(&self) -> &str {
        match self.focus {
            PickerFocus::Title(i) => &self.titles[i],
            PickerFocus::Cell(i) => &self.cells[i].label,
            PickerFocus::Today => &self.today,
        }
    }
}
