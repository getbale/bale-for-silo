//! Settings (ui-pages.md B.2 item 8; behavior-spec PM-Settings; TvSettingsScreen.kt): the categories, the rows of the one
//! with focus, their choice panels and the accent chooser. The settings themselves are the session's (`viewer_settings`) or
//! this Xbox's, which the host keeps; the page is drawn again from them after every event.

mod accent;
mod actions;
mod calls;
mod choices;
mod facts;
mod languages;
mod lines;
mod rows;
mod subtitle_look;

use std::time::Duration;

use bale_core::api::ApiError;
use bale_core::viewer_settings::ViewerSettings;
use ui::settings_content::{self, AccentData, ChoiceData, Content};

pub use self::calls::Call;
use self::choices::Chosen;
use self::facts::{Errors, Facts, Speed};
use self::lines::Shown;
use self::rows::{CategoryId, RowId};
use crate::host::{Attach, OnThisXbox, Request, Setting, Told};
use crate::page::{self, Page, Tickets};

pub type Event = page::Event<settings_content::Event, Call>;
pub type Step = page::Step<Draw, Call>;

/// Playback says how long ago the speed was measured, and counts down when the server wants to be left alone.
const CLOCK: Duration = Duration::from_secs(1);
const CLOCK_TIMER: u8 = 0;

/// A change of the drawn page.
#[derive(Debug, PartialEq)]
pub enum Draw {
    Content(Content),
    /// On a category, or on one of its rows.
    Focus {
        category: usize,
        row: Option<usize>,
    },
    Choices(ChoiceData),
    Accent(AccentData),
}

/// Where focus is, and comes back to.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Target {
    Category(CategoryId),
    Row(RowId),
}

/// A category, and a row in it.
type Place = (usize, Option<usize>);

/// What lies over the rows.
enum Open {
    Choices { row: RowId, chosen: Vec<Chosen> },
    Accent,
    ResetLook,
}

/// The learned limit on its way out: another reset waits for both steps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Resetting {
    Asked,
    /// The server forgot it, and the connection is read again.
    Reading,
}

pub struct SettingsPage {
    settings: ViewerSettings,
    /// Whose settings the page shows.
    viewer: u64,
    facts: Facts,
    shown: Shown,
    target: Target,
    /// Where the drawn page has focus.
    drawn_at: Place,
    /// The drawn page was told to move focus there, and hasn't said yet that it has: what it says of other places is older.
    awaited: Option<Place>,
    open: Option<Open>,
    /// The kinds of changes on their way ([`calls::ChangeKind`]).
    changing: [bool; 4],
    resetting: Option<Resetting>,
    /// The clock's tick on its way.
    tick: Option<u64>,
    is_open: bool,
    tickets: Tickets,
    steps: Vec<Step>,
}

impl SettingsPage {
    /// `settings`: the session's.
    pub fn new(settings: ViewerSettings) -> Self {
        let known = settings.known();
        Self {
            settings,
            viewer: known.viewer,
            facts: Facts {
                known,
                xbox: OnThisXbox::default(),
                shows_audiobooks: false,
                errors: Errors::default(),
                speed: Speed::default(),
                now: 0,
            },
            shown: Shown::default(),
            target: Target::Category(CategoryId::Account),
            drawn_at: (0, None),
            awaited: None,
            open: None,
            changing: [false; 4],
            resetting: None,
            tick: None,
            is_open: false,
            tickets: Tickets::default(),
            steps: Vec::new(),
        }
    }

    // ---- On and off the screen

    /// What is known shows at once, on the row that focus left. Then everything is read again.
    fn open(&mut self, attach: Attach) {
        self.is_open = attach.current;
        self.ask(Request::Page {
            title: "Settings".to_owned(),
        });
        if !attach.current {
            return;
        }
        // The same viewer, but the session forgot the settings meanwhile: a switch of profiles that was cancelled.
        self.viewer = self.settings.known().viewer;
        self.facts.shows_audiobooks = attach.audiobooks;
        self.facts.xbox = attach.on_this_xbox.unwrap_or_default();
        self.facts.errors = Errors {
            appearance: self.facts.errors.appearance.take(),
            ..Errors::default()
        };
        self.facts.speed = Speed::default();
        self.resetting = None;
        // The drawn page is a new one, on its first category.
        self.shown.content = Content::default();
        self.drawn_at = (0, None);
        self.awaited = None;
        self.update();
        let viewer = self.viewer;
        self.ask(Request::ReadAccount);
        self.steps.push(Step::Call(Call::Playback { viewer }));
        self.steps.push(Step::Call(Call::Subtitles { viewer }));
        self.ask(Request::ReadConnection);
    }

    fn close(&mut self) {
        self.is_open = false;
        self.open = None;
        self.tick = None;
    }

    // ---- What the page shows

    fn category(&self) -> CategoryId {
        match self.target {
            Target::Category(category) => category,
            Target::Row(row) => self
                .shown
                .place(row)
                .map_or(CategoryId::Account, |(category, _)| category),
        }
    }

    /// Draws what is new since the last event, and puts focus where it belongs.
    fn update(&mut self) {
        let known = self.settings.known();
        if known.viewer != self.viewer {
            return;
        }
        let category = self.category();
        self.facts.known = known;
        let shown = Shown::of(&self.facts);
        if shown.content != self.shown.content {
            self.draw(Draw::Content(shown.content.clone()));
        }
        self.shown = shown;
        self.leave_lost_row(category);
        self.place_focus();
        self.run_clock();
    }

    /// Focus on a row that went goes to the first row of its category.
    fn leave_lost_row(&mut self, category: CategoryId) {
        if let Target::Row(row) = self.target
            && self.shown.place(row).is_none()
        {
            let first = self.shown.rows_of(category).first();
            self.target = first.map_or(Target::Category(category), |row| Target::Row(*row));
            self.ask(Request::FocusPage);
        }
    }

    fn place_focus(&mut self) {
        let place = match self.target {
            Target::Category(category) => (category as usize, None),
            Target::Row(row) => match self.shown.place(row) {
                Some((category, index)) => (category as usize, Some(index)),
                None => return,
            },
        };
        if place != self.drawn_at {
            self.drawn_at = place;
            self.awaited = Some(place);
            let (category, row) = place;
            self.draw(Draw::Focus { category, row });
        }
    }

    fn run_clock(&mut self) {
        if self.category() != CategoryId::Playback {
            self.tick = None;
        } else if self.tick.is_none() {
            let ticket = self.tickets.issue();
            self.tick = Some(ticket);
            self.steps.push(Step::Wait {
                timer: CLOCK_TIMER,
                ticket,
                after: CLOCK,
            });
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
            Event::Select { category, row } => {
                if let Some(id) = self.row_at((category, Some(row))) {
                    self.awaited = None;
                    self.drawn_at = (category, Some(row));
                    self.target = Target::Row(id);
                    self.select(id);
                }
            }
            Event::ChoiceFocus { name, .. } | Event::AccentFocus { name } => self.say(name),
            Event::Chosen { index } => self.choose(index),
            Event::AccentChosen { index } => {
                self.open = None;
                if let Some(color) = accent::of_swatch(index) {
                    self.keep(Setting::Accent, color.map(str::to_owned));
                }
            }
            Event::AccentCustom { index } => {
                self.open = None;
                if let Some(color) = accent::of_custom(index) {
                    self.keep(Setting::Accent, Some(color.to_owned()));
                }
            }
            Event::ChoiceClosed | Event::AccentClosed => self.open = None,
            // Every category here has rows.
            Event::SelectCategory { .. } => {}
        }
    }

    fn on_focus(&mut self, place: Place, name: String) {
        if self.awaited.is_some_and(|awaited| awaited != place) {
            return;
        }
        self.awaited = None;
        let target = match place {
            (category, None) => CategoryId::ALL.get(category).copied().map(Target::Category),
            place => self.row_at(place).map(Target::Row),
        };
        if let Some(target) = target {
            self.target = target;
            self.drawn_at = place;
        }
        self.say(name);
    }

    fn row_at(&self, (category, row): Place) -> Option<RowId> {
        self.shown.rows.get(category)?.get(row?).copied()
    }

    // ---- The server and the host

    fn on_answer(&mut self, call: &Call, answer: Result<(), ApiError>) {
        if let Call::Change { change, .. } = call {
            self.changing[calls::ChangeKind::of(change) as usize] = false;
            // Stopped: another viewer came, whose page this isn't.
            if self.is_open && !matches!(answer, Err(ApiError::Stopped)) {
                self.on_changed(change, answer.is_ok());
            }
        }
        if self.is_open && answer.is_ok() && !matches!(call, Call::Subtitles { .. }) {
            self.remember_buffering_quality();
        }
    }

    /// This Xbox has the mode for the next start, before the server gives it.
    fn remember_buffering_quality(&mut self) {
        let known = self.settings.known();
        let mode = known.playback.buffering_quality_mode;
        let xbox = &mut self.facts.xbox;
        if known.viewer != self.viewer
            || !mode.known
            || xbox.buffering_quality_mode == Some(mode.value)
        {
            return;
        }
        xbox.buffering_quality_mode = Some(mode.value);
        self.ask(Request::SaveSetting {
            setting: Setting::BufferingQualityMode,
            value: Some(choices::mode_name(mode.value).to_owned()),
        });
    }

    fn on_told(&mut self, told: Told) {
        match told {
            Told::SettingKept {
                setting,
                is_kept,
                value,
            } => self.on_kept(setting, is_kept, value.as_deref()),
            Told::CaptionStyle { style } => self.facts.xbox.xbox_captions = style,
            Told::Account { username } => self.facts.xbox.username = username,
            Told::Connection(connection) => {
                self.resetting.take_if(|step| *step == Resetting::Reading);
                self.facts.xbox.connection = *connection;
            }
            Told::SpeedTested { notice } => {
                self.facts.xbox.connection.is_testing = false;
                self.facts.set_notice(notice);
            }
            Told::LearnedLimitReset { is_done } => self.on_limit_reset(is_done),
            Told::Confirmed => self.on_question_answered(true),
            Told::Dismissed => self.on_question_answered(false),
            _ => {}
        }
    }

    // ---- Small helpers

    fn draw(&mut self, draw: Draw) {
        self.steps.push(Step::Draw(draw));
    }

    fn ask(&mut self, request: Request) {
        self.steps.push(Step::Ask(request));
    }

    /// What a screen reader reads of the focus.
    fn say(&mut self, name: String) {
        self.ask(Request::Focused { index: None, name });
    }
}

impl Page for SettingsPage {
    type Drawn = settings_content::Event;
    type Draw = Draw;
    type Call = Call;

    fn clock(&mut self, now: i64) {
        self.facts.now = now;
    }

    fn step(&mut self, event: Event) -> Vec<Step> {
        match event {
            Event::Open { attach, .. } => self.open(*attach),
            Event::Close => self.close(),
            // A change goes on without the page, and may end while it is off the screen.
            Event::Answered { call, answer } => self.on_answer(&call, answer),
            _ if !self.is_open => {}
            Event::Drawn { event, .. } => self.on_drawn(event),
            Event::TimeUp { ticket, .. } => {
                self.tick.take_if(|tick| *tick == ticket);
            }
            Event::Told(told) => self.on_told(told),
            Event::HostFocus(_) | Event::Field(_) | Event::Outdated => {}
        }
        if self.is_open {
            self.update();
        }
        std::mem::take(&mut self.steps)
    }

    fn describe(&self) -> String {
        format!(
            "settings category={} focus={} open={}",
            self.category().label(),
            match self.target {
                Target::Category(_) => "category",
                Target::Row(row) => row.label(),
            },
            match &self.open {
                None => "none",
                Some(Open::Choices { .. }) => "choices",
                Some(Open::Accent) => "accent",
                Some(Open::ResetLook) => "reset-look",
            },
        )
    }
}

#[cfg(test)]
mod tests;
