//! The Calendar (ui-pages.md B.2 item 6; TvCalendarScreen.kt): the releases of one day at a time, with the month button,
//! the filter and a strip of days over them, and the month picker over the whole screen.

mod art;
mod calls;
mod day;
mod filter;
mod flags;
mod month_picker;
mod months;
mod picker;
mod places;
mod show;
mod words;

use std::collections::HashMap;
use std::time::Duration;

use bale_core::api::ApiError;
use bale_core::artwork_settings::{ArtworkSettings, EpisodeImages};
use bale_core::calendar_calls;
use bale_core::calendar_view as view;
use bale_core::catalog::address::Address;
use bale_core::title_calls::TitleArguments;
use ui::calendar::At;
use ui::calendar_content::{self, Content, DayContent};

use self::art::ArtReads;
use self::calls::MonthId;
pub use self::calls::{Answer, Call};
use self::day::DayLoad;
use self::filter::Filter;
use self::flags::SetFlags;
use self::month_picker::MonthPicker;
use self::months::{Months, Terms};
use self::words::Words;
use crate::card_grid::CARD_RESTS;
use crate::card_menu::flags::{FlagMenu, HasFlagMenu};
use crate::host::{Attach, Request, Setting, Told, focus_in_list};
use crate::page::{self, Page, REST, Tickets};

pub type Event = page::Event<calendar_content::Event, Call>;
pub type Step = page::Step<Draw, Call>;

/// The page's name for a screen reader.
const TITLE: &str = "Calendar";
/// The timer of the day that was just selected.
const SELECTION_RESTS: u8 = CARD_RESTS + 1;
/// How long a day stays selected before it is read (behavior-spec TM-14).
const DWELL: Duration = Duration::from_millis(150);

/// What a page starts with.
#[derive(Debug)]
pub struct Start {
    /// The filter that was kept.
    pub filter: Option<String>,
    /// The viewer's language, then what it falls back to: a culture's name and its parents'.
    pub languages: Vec<String>,
}

/// A change of the drawn page (`ui::win::calendar::CalendarView`).
#[derive(Debug, PartialEq)]
pub enum Draw {
    Header {
        content: Content,
        /// How many days the strip slides.
        slide: i32,
    },
    Day(DayContent),
    /// The month picker; None: it is closed.
    Picker(Option<Box<calendar_content::Picker>>),
    /// On the day: the card. It is told that focus is there, also when it was there before.
    Focus(At, usize),
    /// The page times Select and Menu on a card itself (`ui::card_press`).
    TimeCards,
    /// Select on the card with focus, as if the page didn't time it.
    PressCard,
}

/// What the selected day shows under the strip.
enum DayState {
    Loading,
    Cards,
    Empty,
    Error(String),
}

pub struct CalendarPage {
    words: Words,
    filter: Filter,
    today: i32,
    /// Today when the page is first on screen.
    selected: i32,
    is_new: bool,

    /// None: nobody is signed in.
    terms: Option<Terms>,
    months: Months,
    /// One of them couldn't be read, and may be the next time.
    can_pass: bool,
    /// The day whose cards are on screen: while a newly selected day waits, still the one before.
    shown: Option<(MonthId, i32)>,
    state: DayState,
    loading: Option<DayLoad>,
    /// Counts the loads: what a card's art was read for.
    showing: u64,
    art: ArtReads,
    /// The ticket of the day that waits to be read.
    dwell: Option<u64>,

    /// The card that was opened, by its id and its place then: focus returns to it.
    return_to: Option<(String, usize)>,
    /// What the card menu changed on the cards of the shown day, by their ids.
    flags: HashMap<String, SetFlags>,
    /// The menu of a card, and what was changed in it.
    card_menu: FlagMenu,
    picker: Option<MonthPicker>,
    is_menu_open: bool,

    /// Where focus is on the drawn page, and on which card.
    at: At,
    card: Option<usize>,
    has_host_focus: bool,
    /// The ticket of the card that rests.
    rest: Option<u64>,
    tickets: Tickets,

    is_open: bool,
    /// The ink of a day with releases.
    release_ink: u32,
    /// Unix seconds.
    now: i64,
    steps: Vec<Step>,
    /// What to ask the server for, after everything is drawn.
    calls: Vec<Call>,
}

impl CalendarPage {
    pub fn new(start: &Start) -> Self {
        Self {
            words: Words::new(&start.languages),
            filter: Filter::from_setting(start.filter.as_deref()),
            today: view::FIRST,
            selected: view::FIRST,
            is_new: true,
            terms: None,
            months: Months::new(),
            can_pass: false,
            shown: None,
            state: DayState::Loading,
            loading: None,
            showing: 0,
            art: ArtReads::default(),
            dwell: None,
            return_to: None,
            flags: HashMap::new(),
            card_menu: FlagMenu::default(),
            picker: None,
            is_menu_open: false,
            at: At::Strip,
            card: None,
            has_host_focus: false,
            rest: None,
            tickets: Tickets::default(),
            is_open: false,
            release_ink: 0,
            now: 0,
            steps: Vec::new(),
            calls: Vec::new(),
        }
    }

    // ---- On and off the screen

    /// It takes no focus: whoever comes to the page brings it ([`Told::Entered`], [`Told::RestoreFocus`]).
    fn open(&mut self, attach: Attach, scale: f32) {
        self.is_open = true;
        self.today = view::day_number(attach.today).unwrap_or(self.today);
        if std::mem::take(&mut self.is_new) {
            self.selected = self.today;
        }
        let time = attach.local_time.unwrap_or_default();
        self.words.clock.region = time.clock.clone();
        self.release_ink = attach.look.accent_text;
        self.terms = attach.current.then(|| Terms {
            filter: self.filter.name(),
            time,
            widths: places::widths(scale),
            known: attach.artwork.unwrap_or(ArtworkSettings {
                title_art: None,
                episode_images: EpisodeImages::Unknown,
            }),
        });
        self.ask(Request::Page {
            title: TITLE.to_owned(),
        });
        self.draw(Draw::TimeCards);
        self.show(0);
        self.load_day(&[], false);
    }

    /// The months are read again on the next visit: the viewer may have changed something on a title's page.
    fn close(&mut self) {
        self.is_open = false;
        self.reset_months();
        self.picker = None;
        self.is_menu_open = false;
        self.at = At::Strip;
        self.card = None;
        self.rest = None;
        self.has_host_focus = false;
        self.card_menu.leave();
    }

    fn reset_months(&mut self) {
        self.end_load();
        self.art.forget();
        self.steps.push(Step::End(calls::MONTHS));
        self.months.reset();
        self.forget_gone_day();
    }

    // ---- Focus

    /// Focus on the page at `at`, on the day at the card `index`. The drawn page tells when it is there.
    fn focus(&mut self, at: At, index: usize) {
        // A day that has nothing to focus leaves it where it is.
        if at != At::Grid {
            self.at = at;
        }
        self.draw(Draw::Focus(at, index));
        if !self.has_host_focus {
            self.ask(Request::FocusPage);
        }
    }

    /// Focus is on the strip, and nothing lies over the page.
    fn is_on_strip(&self) -> bool {
        let is_covered = self.picker.is_some() || self.is_menu_open;
        self.has_host_focus && self.at == At::Strip && !is_covered
    }

    fn on_focus(&mut self, at: At, index: i32, name: String) {
        self.at = at;
        self.card = usize::try_from(index).ok().filter(|_| at == At::Grid);
        self.rest_card();
        // Under the picker, a screen reader follows the picker.
        if self.picker.is_none() {
            let count = self.shown_cards().len();
            self.ask(match self.card {
                Some(index) => focus_in_list("", index, count, name),
                None => Request::Focused { index: None, name },
            });
        }
    }

    /// PM-Grid-4: the title of a card that keeps focus for a moment is read ahead.
    fn rest_card(&mut self) {
        self.rest = self.card.map(|_| self.tickets.issue());
        self.steps.extend(self.rest.map(|ticket| Step::Wait {
            timer: CARD_RESTS,
            ticket,
            after: REST,
        }));
    }

    fn rested(&mut self) {
        self.rest = None;
        if !self.has_host_focus {
            return;
        }
        // An episode opens on its series' page.
        let release = self.card.and_then(|index| self.shown_cards().get(index));
        let content_id = release.map(|release| match release.series() {
            Some(series) => series.series_id.to_owned(),
            None => release.id().to_owned(),
        });
        if let Some(content_id) = content_id {
            let title = TitleArguments::for_page(content_id, None);
            self.steps.push(Step::ReadAhead(title));
        }
    }

    /// Back on the page from whatever lay over it, or by the shell.
    fn restore_focus(&mut self) {
        self.show(0);
        if self.return_to.is_none() {
            self.focus(At::Strip, 0);
        } else {
            // A day still on its way does it when it shows.
            self.return_to_release();
        }
    }

    // ---- The cards

    fn shown_cards(&self) -> &[calendar_calls::Card] {
        let cards = || {
            let (month, day) = self.shown?;
            let loaded = self.months.loaded(month)?;
            Some(loaded.month.day(loaded.place(day)?))
        };
        cards().unwrap_or_default()
    }

    fn open_release(&mut self, index: usize, id: String) {
        // While a newly selected day waits, the cards on screen aren't its own.
        let is_selected = self.shown.is_some_and(|(_, day)| day == self.selected);
        let release = self.shown_cards().get(index);
        let Some(release) = release.filter(|release| is_selected && release.id() == id) else {
            return;
        };
        let request = match release.series() {
            Some(series) => Request::Episode {
                series_id: series.series_id.to_owned(),
                season: series.season_number,
                episode_id: Some(series.episode_id.to_owned()),
                library: None,
            },
            None => Request::Title {
                content_id: id.clone(),
                kind: Some(release.kind().to_owned()),
                library: None,
            },
        };
        self.return_to = Some((id, index));
        self.ask(request);
    }

    // ---- The filter

    fn choose_filter(&mut self, filter: Filter) {
        self.filter = filter;
        self.ask(Request::SaveSetting {
            setting: Setting::CalendarFilter,
            value: Some(filter.name().to_owned()),
        });
        if let Some(terms) = &mut self.terms {
            terms.filter = filter.name();
        }
        let before = self.months.starts();
        self.reset_months();
        self.show(0);
        // Once the button has its new name: that is what a screen reader says as focus returns to it.
        self.close_menu();
        self.load_day(&before, false);
    }

    fn close_menu(&mut self) {
        self.is_menu_open = false;
        self.ask(Request::CloseMenu);
        self.at = At::Filter;
        self.draw(Draw::Focus(At::Filter, 0));
    }

    // ---- What happens

    fn on_answer(&mut self, call: Call, answer: Result<Answer, ApiError>) {
        match call {
            Call::Card(call) => self.card_answered(call, answer),
            Call::Month { id, arguments } => {
                let month = answer.and_then(|answer| match answer {
                    Answer::Month(facts, month) => Ok((facts, month)),
                    _ => Err(ApiError::Unreadable),
                });
                self.on_month(id, arguments.settings, month);
            }
            Call::Art {
                month,
                day,
                showing,
                arguments,
            } => {
                let art = match &answer {
                    Ok(Answer::Art(art)) => Some(art),
                    _ => None,
                };
                self.on_art((showing, month, day), &arguments.card.id, art);
            }
        }
    }

    fn on_drawn(&mut self, event: calendar_content::Event) {
        use calendar_content::Event;
        match event {
            Event::Focus(at, index, name) => self.on_focus(at, index, name),
            Event::Step(days) => {
                let day = view::step(self.selected, days, days.abs() > 1);
                self.select_day(day.unwrap_or(self.selected), true);
            }
            // A day that waits is read now, and entered when it shows.
            Event::Enter if self.dwell.is_some() => self.load_day(&[], true),
            Event::Enter => self.focus(At::Grid, 0),
            Event::Press(press) => self.card_pressed(press),
            Event::Open(index, id) => self.open_release(index, id),
            Event::Retry => self.retry(),
            Event::Chosen(At::Month, _) => self.open_picker(),
            Event::Chosen(_, button) => {
                self.is_menu_open = true;
                let menu = self.filter.menu(&self.words, button);
                self.ask(Request::ShowMenu(menu));
            }
            Event::Want(keys) => {
                let pictures = keys.into_iter().map(|key| {
                    let address = Address::web(&key);
                    (key, address)
                });
                self.steps.push(Step::Pictures(pictures.collect()));
            }
            Event::Picker(input) => self.on_picker(input),
            Event::PickerFailed => self.close_picker(At::Month),
        }
    }

    fn on_told(&mut self, told: Told) {
        if self.told_of_menu(&told) {
            return;
        }
        match told {
            Told::Look(look) => self.release_ink = look.accent_text,
            Told::MenuChosen { row } if self.is_menu_open => {
                if let Some(filter) = Filter::EVERY.get(row) {
                    self.choose_filter(*filter);
                }
            }
            Told::MenuBack | Told::MenuLeft | Told::MenuFailed if self.is_menu_open => {
                self.close_menu();
            }
            Told::Entered => self.focus(At::Strip, 0),
            Told::RestoreFocus => self.restore_focus(),
            Told::OverShellFailed => self.close_picker(At::Month),
            Told::ServerBack => self.retry_lost(),
            // Of other pages.
            _ => {}
        }
    }

    fn on_time(&mut self, ticket: u64) {
        if self.dwell == Some(ticket) {
            self.load_day(&[], false);
        } else if self.rest == Some(ticket) {
            self.rested();
        }
    }

    // ---- Small helpers

    fn draw(&mut self, draw: Draw) {
        self.steps.push(Step::Draw(draw));
    }

    fn ask(&mut self, request: Request) {
        self.steps.push(Step::Ask(request));
    }
}

impl Page for CalendarPage {
    type Drawn = calendar_content::Event;
    type Draw = Draw;
    type Call = Call;

    fn clock(&mut self, now: i64) {
        self.now = now;
    }

    fn step(&mut self, event: Event) -> Vec<Step> {
        match event {
            Event::Open { attach, scale } => self.open(*attach, scale),
            Event::Close => self.close(),
            Event::HostFocus(has_focus) => {
                self.has_host_focus = has_focus;
                if has_focus {
                    self.rest_card();
                } else {
                    self.card_menu.lose_focus();
                }
            }
            // A change that the viewer made before leaving goes on.
            Event::Answered {
                call: Call::Card(call),
                answer,
            } => self.card_answered(call, answer),
            _ if !self.is_open => {}
            Event::Drawn { event, .. } => self.on_drawn(event),
            Event::Answered { call, answer } => self.on_answer(call, answer),
            Event::TimeUp { timer, ticket } => {
                if !self.hold_is_over(timer, ticket) {
                    self.on_time(ticket);
                }
            }
            Event::Told(told) => self.on_told(told),
            Event::Field(_) | Event::Outdated => {}
        }
        let calls = self.calls.drain(..).map(Step::Call);
        self.steps.extend(calls);
        std::mem::take(&mut self.steps)
    }

    fn describe(&self) -> String {
        let day = view::civil(self.selected);
        let date = format!("{:04}-{:02}-{:02}", day.year, day.month, day.day);
        format!("calendar day={date} filter={}", self.filter.name())
    }
}

#[cfg(test)]
mod tests;
