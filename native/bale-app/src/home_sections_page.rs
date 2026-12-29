//! Customize Home (ui-pages.md B.2 item 8, Home sections; tvOS TVHomeCustomizeOverlay.swift): the rows of the profile's Home
//! as cards in one column, the visible ones first. At rest Select grabs a row and Right opens its options; a grabbed one
//! moves with Up and Down, Select places it, and Back puts it back. Back or Done saves once and leaves. The layout is the
//! server's, so it follows the profile to every device.

mod calls;
mod panels;
mod show;

use std::collections::HashMap;

use bale_core::api::ApiError;
use bale_core::artwork_settings::ArtworkSettings;
use bale_core::home_layout::{Editor, HomeLayout, Row, RowChoices, RowPreview, new_id};
use bale_core::landing_calls::HomeArguments;
use bale_core::page_calls::Widths;
use bale_core::region_formats::Grouping;
use ui::home_sections::At;
use ui::home_sections_content::{self, Content};

pub use self::calls::Call;
use self::calls::{Answer, READS};
use self::panels::{Action, Panel};
use crate::host::{Attach, Button, Menu, Request, Told, focus_in_list};
use crate::page::{self, Page, Tickets};

pub type Event = page::Event<home_sections_content::Event, Call>;
pub type Step = page::Step<Draw, Call>;

const LOADING: &str = "Loading Home rows…";
const LOAD_FAILED: &str = "Couldn’t load your Home rows. Try again when the server is reachable.";
const LOADING_CHOICES: &str = "Loading rows you can add…";
const SAVING: &str = "Saving…";
const SAVE_FAILED: &str = "Couldn’t save your Home rows. Check the connection and try again.";
const RESETTING: &str = "Resetting…";
const RESET_FAILED: &str = "Couldn’t reset your Home rows. Check the connection and try again.";

/// A change of the drawn page.
#[derive(Debug, PartialEq)]
pub enum Draw {
    Content(Content),
    Focus(At),
}

/// The pills, in their order on screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pill {
    Add,
    Options,
    Done,
}

impl Pill {
    const ALL: [Self; 3] = [Self::Add, Self::Options, Self::Done];

    fn label(self) -> &'static str {
        match self {
            Self::Add => "Add row",
            Self::Options => "Options",
            Self::Done => "Done",
        }
    }
}

enum Mode {
    /// The layout is on its way.
    Loading,
    Rest,
    /// The row with focus moves. `before`: the rows as they were.
    Grabbed {
        before: Vec<Row>,
    },
    Panel(Panel),
    /// Whether to reset.
    Question,
    /// A write, or the read of what can be added, is on its way; the hint line says which. Keys wait.
    Busy(&'static str),
}

pub struct HomeSectionsPage {
    /// None: the layout isn't here.
    editor: Option<Editor>,
    /// What Home says of its rows, by their ids.
    previews: HashMap<String, RowPreview>,
    thousands: Grouping,
    artwork: ArtworkSettings,
    mode: Mode,
    /// The row that had focus last.
    focused: Option<String>,
    /// The drawn page was told to move focus there, and hasn't said yet that it has: what it says of other places is older.
    awaited: Option<At>,
    /// The last write that failed, until the rows are read again.
    error: Option<&'static str>,
    /// In the place of rows.
    message: Option<&'static str>,
    /// The layout couldn't be read, and may be the next time.
    can_pass: bool,
    hint: &'static str,
    drawn: Content,
    is_open: bool,
    /// The visits, by which a write's answer is known for this one's.
    visits: Tickets,
    steps: Vec<Step>,
}

impl Default for HomeSectionsPage {
    fn default() -> Self {
        Self {
            editor: None,
            previews: HashMap::new(),
            thousands: Grouping::default(),
            artwork: ArtworkSettings::default(),
            mode: Mode::Loading,
            focused: None,
            awaited: None,
            error: None,
            message: None,
            can_pass: false,
            hint: "",
            drawn: Content::default(),
            is_open: false,
            visits: Tickets::default(),
            steps: Vec::new(),
        }
    }
}

impl HomeSectionsPage {
    // ---- On and off the screen

    /// Every visit starts anew.
    fn open(&mut self, attach: Attach) {
        self.visits.issue();
        *self = Self {
            is_open: attach.current,
            thousands: attach.thousands,
            artwork: attach.artwork.unwrap_or_default(),
            visits: std::mem::take(&mut self.visits),
            ..Self::default()
        };
        self.ask(Request::Page {
            title: show::TITLE.to_owned(),
        });
        if self.is_open {
            self.show_loading();
            self.focus_pill(Pill::Done);
            self.read_rows();
        }
    }

    fn show_loading(&mut self) {
        self.message = Some(LOADING);
        self.set_mode(Mode::Loading);
    }

    fn read_rows(&mut self) {
        self.can_pass = false;
        self.steps.push(Step::End(READS));
        let home = HomeArguments {
            widths: Widths::TV,
            known: self.artwork,
            shown: None,
        };
        self.call(Call::Previews(home));
        self.call(Call::Layout);
    }

    /// Nothing that comes now counts any more.
    fn leave(&mut self) {
        self.is_open = false;
        self.ask(Request::GoBack);
    }

    // ---- What the page shows

    fn set_mode(&mut self, mode: Mode) {
        self.mode = mode;
        if let Some(hint) = self.hint_now() {
            self.hint = hint;
        }
    }

    /// Draws what is new since the last time.
    fn show(&mut self) {
        let content = self.content();
        if content != self.drawn {
            self.drawn.clone_from(&content);
            self.steps.push(Step::Draw(Draw::Content(content)));
        }
    }

    fn focus_at(&mut self, at: At) {
        self.show();
        self.awaited = Some(at);
        self.steps.push(Step::Draw(Draw::Focus(at)));
        self.ask(Request::FocusPage);
    }

    fn focus_pill(&mut self, pill: Pill) {
        self.focus_at(At::Pill(pill as usize));
    }

    /// False: there is no such row.
    fn focus_row(&mut self, id: &str) -> bool {
        let editor = self.editor.as_ref();
        let index = editor.and_then(|editor| editor.shown().position(|row| row.id == id));
        let Some(index) = index else {
            return false;
        };
        self.focused = Some(id.to_owned());
        self.focus_at(At::Row(index));
        true
    }

    /// The row that had focus last. False: it is gone, or none had.
    fn focus_last_row(&mut self) -> bool {
        self.focused.clone().is_some_and(|id| self.focus_row(&id))
    }

    fn focus_first_row(&mut self) {
        let first = self.row_at(0);
        if !first.is_some_and(|id| self.focus_row(&id)) {
            self.focus_pill(Pill::Add);
        }
    }

    fn row_at(&self, index: usize) -> Option<String> {
        let row = self.editor.as_ref()?.shown().nth(index)?;
        Some(row.id.clone())
    }

    // ---- The drawn page's events

    fn on_drawn(&mut self, event: home_sections_content::Event) {
        use home_sections_content::Event;
        match event {
            Event::Focus(kind, index, name) => self.on_focus(kind, index, name),
            Event::Pill(index) => match Pill::ALL.get(index) {
                Some(Pill::Add) => self.read_choices(),
                Some(Pill::Options) => self.open_page_options(),
                Some(Pill::Done) => self.back(),
                None => {}
            },
            Event::Select(index, top) => self.select(index, top),
            Event::Options(index, top) => self.open_row_options(index, top),
            Event::Step(by) => self.step_grabbed(by),
            Event::Want(keys) => self.want(&keys),
            Event::Back => self.back(),
        }
    }

    fn on_focus(&mut self, kind: i32, index: i32, name: String) {
        let index = usize::try_from(index).unwrap_or(0);
        let is_row = kind == 1;
        let at = if is_row {
            At::Row(index)
        } else {
            At::Pill(index)
        };
        if self.awaited.is_some_and(|awaited| awaited != at) {
            return;
        }
        self.awaited = None;
        if is_row && let Some(id) = self.row_at(index) {
            self.focused = Some(id);
        }
        let rows = self.editor.as_ref().filter(|_| is_row);
        self.ask(match rows.map(|editor| editor.shown().count()) {
            Some(count) => focus_in_list("", index, count, name),
            None => Request::Focused { index: None, name },
        });
    }

    fn select(&mut self, index: usize, top: f32) {
        match self.mode {
            Mode::Grabbed { .. } => self.set_mode(Mode::Rest),
            Mode::Rest => {
                let row = self.editor.as_ref().and_then(|e| e.shown().nth(index));
                // A hidden row has no place among the visible ones that it could move to.
                if row.is_some_and(|row| row.hidden) {
                    self.open_row_options(index, top);
                } else {
                    self.grab(index);
                }
            }
            _ => {}
        }
    }

    fn grab(&mut self, index: usize) {
        if let (Some(id), Some(editor)) = (self.row_at(index), &self.editor) {
            let before = editor.rows().to_vec();
            self.focused = Some(id);
            self.set_mode(Mode::Grabbed { before });
        }
    }

    fn step_grabbed(&mut self, by: i32) {
        if !matches!(self.mode, Mode::Grabbed { .. }) {
            return;
        }
        if let (Some(id), Some(editor)) = (self.focused.clone(), &mut self.editor)
            && editor.step(&id, by)
        {
            self.focus_row(&id);
        }
    }

    fn want(&mut self, keys: &str) {
        let keys: Vec<String> = serde_json::from_str(keys).unwrap_or_default();
        let pictures = keys.into_iter().map(|key| {
            let mut pictures = self.previews.values().flat_map(|row| &row.pictures);
            let picture = pictures.find(|picture| picture.url() == key).cloned();
            (key, picture)
        });
        let pictures = pictures.collect();
        self.steps.push(Step::Pictures(pictures));
    }

    fn back(&mut self) {
        match &mut self.mode {
            Mode::Rest | Mode::Loading => self.save_and_leave(),
            Mode::Grabbed { before } => {
                let before = std::mem::take(before);
                if let Some(editor) = &mut self.editor {
                    editor.restore(before);
                }
                self.set_mode(Mode::Rest);
                self.focus_last_row();
            }
            Mode::Panel(_) => self.close_panel(),
            // The question has Back itself.
            Mode::Question | Mode::Busy(_) => {}
        }
    }

    // ---- The panels

    fn open_row_options(&mut self, index: usize, top: f32) {
        let Some(id) = self.row_at(index) else {
            return;
        };
        if matches!(self.mode, Mode::Rest)
            && let Some(editor) = &self.editor
            && let Some((panel, menu)) = panels::of_row(editor, &id, top)
        {
            self.focused = Some(id);
            self.open_panel(panel, menu);
        }
    }

    fn open_page_options(&mut self) {
        if matches!(self.mode, Mode::Rest) {
            let (panel, menu) = panels::of_page();
            self.open_panel(panel, menu);
        }
    }

    fn read_choices(&mut self) {
        if matches!(self.mode, Mode::Rest) && self.editor.is_some() {
            self.set_mode(Mode::Busy(LOADING_CHOICES));
            self.call(Call::Choices);
        }
    }

    fn open_choices(&mut self, choices: RowChoices) {
        if let Some(editor) = &self.editor {
            let (panel, menu) = panels::of_choices(editor, choices, &self.thousands);
            self.open_panel(panel, menu);
        }
    }

    fn open_panel(&mut self, panel: Panel, menu: Menu) {
        self.set_mode(Mode::Panel(panel));
        self.ask(Request::ShowMenu(menu));
    }

    /// Nothing was chosen.
    fn close_panel(&mut self) {
        let Mode::Panel(panel) = &self.mode else {
            return;
        };
        let returns_to = panel.returns_to;
        self.set_mode(Mode::Rest);
        self.ask(Request::CloseMenu);
        if let Some(pill) = returns_to {
            self.focus_pill(pill);
        } else if !self.focus_last_row() {
            self.focus_first_row();
        }
    }

    fn choose(&mut self, row: usize) {
        let Mode::Panel(panel) = &mut self.mode else {
            return;
        };
        let Some(action) = panel.actions.get_mut(row).and_then(Option::take) else {
            return;
        };
        self.set_mode(Mode::Rest);
        self.ask(Request::CloseMenu);
        self.carry_out(action);
    }

    fn carry_out(&mut self, action: Action) {
        if action == Action::AskToReset {
            self.ask_to_reset();
            return;
        }
        let Some(editor) = &mut self.editor else {
            return;
        };
        let focus = match action {
            Action::SetHidden { id, hidden } => {
                editor.set_hidden(&id, hidden);
                id
            }
            Action::MoveToTop(id) => {
                editor.move_to_top(&id);
                id
            }
            Action::MoveToBottom(id) => {
                editor.move_to_bottom(&id);
                id
            }
            Action::Add { title, source } => editor.add(&title, &source, new_id()),
            Action::Delete(id) => {
                editor.delete(&id);
                id
            }
            Action::AskToReset => return,
        };
        // A deleted one is gone.
        if !self.focus_row(&focus) {
            self.focus_first_row();
        }
    }

    // ---- Saving and the reset

    fn save_and_leave(&mut self) {
        let changed = self.editor.as_ref().filter(|editor| editor.has_changes());
        let Some(editor) = changed else {
            self.leave();
            return;
        };
        let overrides = editor.overrides(new_id);
        let visit = self.visits.last();
        self.set_mode(Mode::Busy(SAVING));
        self.call(Call::Save { visit, overrides });
    }

    fn ask_to_reset(&mut self) {
        self.set_mode(Mode::Question);
        self.ask(Request::Question {
            title: "Reset to Server Default?".to_owned(),
            text: "This restores the server’s default rows and order for your profile.".to_owned(),
            scrolls: false,
            confirm: "Reset Layout",
            alternative: None,
            other: "Cancel",
            first: Button::Other,
        });
    }

    fn on_question_answered(&mut self, is_confirmed: bool) {
        if !matches!(self.mode, Mode::Question) {
            return;
        }
        if is_confirmed {
            let visit = self.visits.last();
            self.set_mode(Mode::Busy(RESETTING));
            self.call(Call::Reset { visit });
        } else {
            self.set_mode(Mode::Rest);
            self.focus_pill(Pill::Options);
        }
    }

    // ---- The server and the host

    fn on_answer(&mut self, call: &Call, answer: Result<Answer, ApiError>) {
        match (call, answer) {
            (Call::Layout, Ok(Answer::Layout(layout))) => self.on_layout(layout),
            (Call::Layout, answer) => {
                self.can_pass = answer.is_err_and(|error| error.can_pass());
                self.message = Some(LOAD_FAILED);
                self.set_mode(Mode::Rest);
                self.focus_pill(Pill::Done);
            }
            (_, Ok(Answer::Previews { rows, artwork })) => {
                self.take_previews(&rows);
                if let Some(artwork) = artwork {
                    self.ask(Request::KeepArtwork { artwork });
                }
            }
            // The rows are there without them.
            (Call::Previews(_), _) => {}
            (_, Ok(Answer::Choices(choices))) => self.open_choices(choices),
            (Call::Choices, _) => self.open_choices(RowChoices::curated()),
            (Call::Save { visit, .. } | Call::Reset { visit }, _)
                if *visit != self.visits.last() => {}
            (Call::Save { .. }, Ok(_)) => self.leave(),
            (Call::Save { .. }, Err(_)) => {
                self.error = Some(SAVE_FAILED);
                self.set_mode(Mode::Rest);
                if !self.focus_last_row() {
                    self.focus_pill(Pill::Done);
                }
            }
            (Call::Reset { .. }, Ok(_)) => {
                self.editor = None;
                self.show_loading();
                self.read_rows();
            }
            (Call::Reset { .. }, Err(_)) => {
                self.error = Some(RESET_FAILED);
                self.set_mode(Mode::Rest);
                self.focus_pill(Pill::Options);
            }
        }
    }

    fn on_layout(&mut self, layout: HomeLayout) {
        self.editor = Some(Editor::new(layout));
        self.error = None;
        self.message = None;
        self.set_mode(Mode::Rest);
        self.focus_first_row();
    }

    fn take_previews(&mut self, rows: &[RowPreview]) {
        let rows = rows.iter().map(|row| (row.id.clone(), row.clone()));
        self.previews.extend(rows);
    }

    fn on_told(&mut self, told: &Told) {
        match told {
            Told::MenuChosen { row } => self.choose(*row),
            Told::MenuBack | Told::MenuLeft => self.close_panel(),
            // The page stays as it was, with focus where it is.
            Told::MenuFailed if matches!(self.mode, Mode::Panel(_)) => self.set_mode(Mode::Rest),
            Told::Confirmed => self.on_question_answered(true),
            Told::Dismissed => self.on_question_answered(false),
            Told::ServerBack if self.can_pass => {
                self.show_loading();
                self.read_rows();
            }
            _ => {}
        }
    }

    // ---- Small helpers

    /// The page says first that it waits.
    fn call(&mut self, call: Call) {
        self.show();
        self.steps.push(Step::Call(call));
    }

    fn ask(&mut self, request: Request) {
        self.steps.push(Step::Ask(request));
    }
}

impl Page for HomeSectionsPage {
    type Drawn = home_sections_content::Event;
    type Draw = Draw;
    type Call = Call;

    fn step(&mut self, event: Event) -> Vec<Step> {
        match event {
            Event::Open { attach, .. } => self.open(*attach),
            Event::Close => self.is_open = false,
            _ if !self.is_open => {}
            Event::Drawn { event, .. } => self.on_drawn(event),
            Event::Answered { call, answer } => self.on_answer(&call, answer),
            Event::Told(told) => self.on_told(&told),
            Event::HostFocus(_) | Event::TimeUp { .. } | Event::Field(_) | Event::Outdated => {}
        }
        if self.is_open {
            self.show();
        }
        std::mem::take(&mut self.steps)
    }

    fn describe(&self) -> String {
        let editor = self.editor.as_ref();
        let count = |of: fn(&Editor) -> usize| editor.map_or(0, of);
        format!(
            "home sections mode={} rows={} visible={} changed={} error={}",
            match self.mode {
                Mode::Loading => "loading",
                Mode::Rest => "rest",
                Mode::Grabbed { .. } => "grabbed",
                Mode::Panel(_) => "panel",
                Mode::Question => "question",
                Mode::Busy(_) => "busy",
            },
            count(|editor| editor.rows().len()),
            count(|editor| editor.visible().count()),
            editor.is_some_and(Editor::has_changes),
            self.error.is_some(),
        )
    }
}

#[cfg(test)]
mod tests;
