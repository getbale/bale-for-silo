//! What lies over every page: one layer for the whole window. It holds the toast, and one thing that has every key while it
//! is open: a dialog, the PIN pad or a menu. A page asks for them ([`Request`]), and so does the host for its own pages
//! ([`host::Ask`]).
//!
//! It is a state like a page ([`crate::page`]): an event goes in, and what is to be done comes out, in its order. It draws
//! nothing and keeps no time itself. native/bale-native runs it (`app_abi/overlays.rs`), one for the window, and
//! `OverlayLayer.cs` is its place there.
//!
//! [`Request`]: crate::host::Request

mod asked;
mod card_menu;
pub mod dialogs;
pub mod host;
pub(crate) mod layout;
mod menu;
mod menu_places;
mod open;
mod pin_pad;
mod status;
mod toasts;

use std::time::Duration;

use ui::input::Action;

pub use self::asked::Asked;
use self::asked::{Link, Pin};
use self::dialogs::{Answer, Dialog};
use self::host::Room;
pub use self::open::Asker;
use self::open::{Open, What};
use self::pin_pad::PinPad;
use self::status::Status;
pub use self::toasts::Toast;
use self::toasts::Toasts;
use crate::host::Told;

/// The window, in the units its places are in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Window {
    pub width: f32,
    pub height: f32,
    /// How many pixels one of them is.
    pub scale: f32,
}

#[derive(Default)]
pub struct Overlays {
    window: Option<Window>,
    /// Marks what is chosen, and the toast's edge.
    accent: u32,
    toasts: Toasts,
    open: Option<Open>,
    /// The host's focus is on the layer.
    has_focus: bool,
    /// A link whose code the host is making ([`Step::MakeCode`]).
    link: Option<(u64, Asker, Link)>,
    /// A menu whose place is asked for ([`Step::FindButton`]).
    waiting_menu: Option<menu::Waiting>,
    /// A card's menu that isn't open yet.
    coming_card: Option<card_menu::Coming>,
    status: Status,
    issued: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// It has this size from now on.
    Window(Window),
    Accent(u32),
    /// The app is suspended, or it is back.
    Power(bool),
    /// Somebody asks for something, under a [number](Overlays::number) of its own.
    Asked {
        number: u64,
        asker: Asker,
        asked: Asked,
    },
    /// This page left the screen, or is about to.
    PageLeft(u64),
    /// The page that this question of the host was for is gone.
    QuestionLeft {
        number: u64,
    },
    /// The host's focus came to the layer or left it.
    HasFocus(bool),
    /// The answer to [`Step::MakeCode`], as SVG.
    Code {
        number: u64,
        svg: Option<String>,
    },
    /// What came of [`Step::OpenDialog`] or [`Step::OpenMenu`].
    Drawn {
        number: u64,
        is_drawn: bool,
    },
    /// The drawing moved its focus to this.
    Focused {
        number: u64,
        index: usize,
        name: String,
    },
    /// This was pressed in the drawing.
    Chosen {
        number: u64,
        index: usize,
    },
    /// The answer to [`Step::FindButton`]: left, top, width and height in parts of the page's width; None: it has no place.
    Button {
        number: u64,
        place: Option<[f32; 4]>,
    },
    /// The answer to [`Step::FindCard`]: left, top, width and height of its art, in the window's units. None: it has no place.
    Card {
        number: u64,
        art: Option<[f32; 4]>,
    },
    /// [`Step::Picture`] is in this file.
    Picture {
        number: u64,
        path: String,
    },
    /// The answer to [`Step::OpenLink`]: whether a browser took it.
    LinkOpened {
        number: u64,
        is_opened: bool,
    },
    /// [`Step::AnswerSoon`]'s time has come.
    AnswerNow {
        number: u64,
    },
    /// The answer to [`Step::FindRoom`]; None: there is no bar.
    Room {
        toast: u64,
        room: Option<Room>,
    },
    /// Take this toast away, if it is still there.
    HideToast {
        toast: u64,
    },
    /// What came of [`Step::DrawToast`].
    ToastDrawn {
        toast: u64,
        is_drawn: bool,
    },
    TimeUp {
        timer: Timer,
        ticket: u64,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Timer {
    /// The toast's time is over.
    Toast,
    /// The status line's.
    Status,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// Ask the host where the bar of the page on screen has room for this toast ([`Event::Room`]).
    FindRoom {
        toast: u64,
    },
    /// Draw it, in the place of the one that shows ([`Event::ToastDrawn`]).
    DrawToast {
        toast: u64,
        content: Box<ui::toast::Content>,
        scale: f32,
    },
    ClearToast,
    /// Draw this line near the bottom of the window, in the place of the one that shows.
    DrawStatus {
        text: String,
        window: Window,
    },
    ClearStatus,
    /// Open this drawing, in the place of what is open ([`Event::Drawn`]). What fills a profile's circle is a file of the
    /// app's, in its Assets.
    OpenDialog {
        number: u64,
        content: Box<ui::dialog::Content>,
        window: Window,
    },
    /// The open dialog looks like this now.
    DrawDialog(Box<ui::dialog::Content>),
    /// Say where this button of the title's page on screen is ([`Event::Button`]).
    FindButton {
        number: u64,
        button: usize,
    },
    /// Say where the card with focus is on the page on screen ([`Event::Card`]).
    FindCard {
        number: u64,
    },
    /// Open this menu, in the place of what is open ([`Event::Drawn`]).
    OpenMenu {
        number: u64,
        content: Box<ui::panel::Content>,
        window: Window,
    },
    /// The open menu looks like this now. Its focus stays where it is.
    DrawMenu(Box<ui::panel::Content>),
    /// A key for the drawing.
    Press(Action),
    /// The drawing shows its focus, or doesn't.
    SetActive(bool),
    /// The window has another size while something is open.
    Resize(Window),
    /// [`Event::Power`] while something is open.
    Power(bool),
    /// The layer has every key from now on, under this name for a screen reader.
    TakeFocus {
        name: String,
    },
    /// Whatever had the focus before has it again. The drawing is still there.
    GiveFocusBack,
    /// Take the drawing away.
    Erase,
    /// Nothing over the page has the keys any more.
    Closed,
    /// A screen reader reads what has focus in the drawing.
    Focused {
        index: usize,
        name: String,
    },
    /// The answer for this page.
    Tell {
        app: u64,
        told: Told,
    },
    /// The answer to a question of the host.
    Answer {
        number: u64,
        answer: Answer,
    },
    /// The drawing didn't open: [`Event::AnswerNow`] after this turn. The label is what Back answers, for the log.
    AnswerSoon {
        number: u64,
        as_label: String,
    },
    /// Make a QR code of this address ([`Event::Code`]).
    MakeCode {
        number: u64,
        address: String,
    },
    /// Get this picture ([`Event::Picture`]).
    Picture {
        number: u64,
        url: String,
    },
    /// Give this link to a browser ([`Event::LinkOpened`]).
    OpenLink {
        number: u64,
        address: String,
    },
    /// A screen reader reads this once: at once when it is urgent, else when it has nothing else to say. Empty: there is
    /// nothing any more.
    Announce {
        text: String,
        is_urgent: bool,
    },
    /// [`Event::TimeUp`] after a while. A timer runs once at a time.
    Wait {
        timer: Timer,
        ticket: u64,
        after: Duration,
    },
}

impl Overlays {
    /// The next number for what is asked for.
    pub fn number(&mut self) -> u64 {
        self.issued += 1;
        self.issued
    }

    /// Whether this toast is still the one that shows.
    pub fn is_showing(&self, toast: u64) -> bool {
        self.toasts.is_showing(toast)
    }

    pub fn step(&mut self, event: Event) -> Vec<Step> {
        match event {
            Event::Window(window) => self.resize(window),
            Event::Accent(accent) => {
                self.accent = accent;
                Vec::new()
            }
            Event::Power(is_on) if self.is_open() => vec![Step::Power(is_on)],
            Event::Power(_) => Vec::new(),
            Event::Asked {
                number,
                asker,
                asked,
            } => self.asked(number, asker, asked),
            Event::PageLeft(app) => self.asker_left(Asker::Page(app), None),
            Event::QuestionLeft { number } => self.asker_left(Asker::Host, Some(number)),
            Event::HasFocus(has_focus) => self.focus_moved(has_focus),
            Event::Code { number, svg } => self.code_made(number, svg),
            Event::Drawn { number, is_drawn } => self.drawn(number, is_drawn),
            Event::Focused {
                number,
                index,
                name,
            } => self.focused(number, index, name),
            Event::Chosen { number, index } => self.chosen(number, index),
            Event::Button { number, place } => self.button_found(number, place),
            Event::Card { number, art } => self.card_found(number, art),
            Event::Picture { number, path } => self.picture_came(number, path),
            Event::LinkOpened { number, is_opened } => self.link_opened(number, is_opened),
            Event::AnswerNow { number } => self.dismiss_this(number),
            Event::Room { toast, room } => match self.window {
                Some(window) => self.toasts.place(toast, room, window, self.accent),
                None => self.toasts.hide(toast),
            },
            Event::ToastDrawn { toast, is_drawn } => self.toasts.drawn(toast, is_drawn),
            Event::HideToast { toast } => self.toasts.hide(toast),
            Event::TimeUp {
                timer: Timer::Toast,
                ticket,
            } => self.toasts.hide(ticket),
            Event::TimeUp {
                timer: Timer::Status,
                ticket,
            } => self.status.time_up(ticket),
        }
    }

    fn asked(&mut self, number: u64, asker: Asker, asked: Asked) -> Vec<Step> {
        match asked {
            Asked::Toast(toast) => self.toasts.ask(number, toast),
            Asked::Dialog(dialog) => self.show_dialog(number, asker, dialog),
            Asked::Pin(Pin { title, profile }) => {
                let pad = PinPad::new(title, profile);
                let picture = pad.picture().map(str::to_owned);
                let mut steps = self.show(number, asker, What::Pin(pad));
                steps.extend(picture.map(|url| Step::Picture { number, url }));
                steps
            }
            Asked::Pad(change) => self.change_pad(asker, change),
            Asked::Menu(menu) => self.ask_for_menu(number, asker, menu),
            Asked::MenuRows(rows) => self.update_menu(asker, rows),
            Asked::CloseMenu => self.close_menu(asker),
            Asked::CardMenuComes => self.card_menu_comes(number, asker),
            Asked::CardMenu(entries) => self.show_card_menu(number, asker, entries),
            Asked::Status(text) => self.status.show(number, asker, text, self.window),
            Asked::ReadOn { title, text } => self.read_on(asker, title, text),
            Asked::Link(link) => {
                let address = link.address.clone();
                self.link = Some((number, asker, link));
                vec![Step::MakeCode { number, address }]
            }
        }
    }

    /// There is nothing to show without a code.
    fn code_made(&mut self, number: u64, svg: Option<String>) -> Vec<Step> {
        let link = self.link.take_if(|(waiting, ..)| *waiting == number);
        let (Some((_, asker, link)), Some(svg)) = (link, svg) else {
            return Vec::new();
        };
        let dialog = Dialog::link(link.title, link.text, link.address, svg);
        self.show_dialog(number, asker, dialog)
    }

    fn resize(&mut self, window: Window) -> Vec<Step> {
        if self.window.replace(window) == Some(window) {
            return Vec::new();
        }
        let mut steps = self.status.draw(self.window);
        if self.is_open() {
            steps.push(Step::Resize(window));
            steps.extend(self.find_button_again());
        }
        steps
    }

    fn focus_moved(&mut self, has_focus: bool) -> Vec<Step> {
        self.has_focus = has_focus;
        if self.is_open() {
            vec![Step::SetActive(has_focus)]
        } else {
            Vec::new()
        }
    }

    /// The toast that shows, for the debug server: what it says and the kind of its place.
    #[cfg(any(test, feature = "debug-probes"))]
    pub fn toast(&self) -> Option<(&Toast, &'static str)> {
        self.toasts.shown()
    }

    /// The same of the status line.
    #[cfg(any(test, feature = "debug-probes"))]
    pub fn status(&self) -> Option<&str> {
        self.status.text()
    }
}

#[cfg(test)]
mod tests;
