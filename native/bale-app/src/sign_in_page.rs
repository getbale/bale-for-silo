//! Sign-in (ui-pages.md B.2 item 9; TvServerSetupScreen.kt, TvLoginScreen.kt): the server's address, with a question before
//! anything goes to one without encryption; then a code that somebody approves on a phone, and beside it, for a server that
//! takes passwords, a username and a password. The servers, the accounts and the login itself are the host's: the page asks
//! it to use a server, and hands over the login of whoever signed in, once.

mod address;
mod calls;
mod code;
mod focus;
mod password;
#[cfg(any(test, feature = "debug-probes"))]
mod sample;
mod show;
mod texts;
#[cfg(not(any(test, feature = "debug-probes")))]
mod viewer_build;

use std::sync::Arc;

use bale_core::api::ApiError;
use bale_core::saved_servers::SavedServerState;
use ui::input::Action;
use ui::signin_content;
use ui::text_entry::Notice;

use self::address::AddressForm;
use self::calls::{Answer, Call, Task};
use self::code::ServerLogin;
use self::focus::{ADDRESS, At, PASSWORD, PORT, USERNAME};
use self::password::PasswordForm;
use crate::host::{Attach, Request, SignInDevice, Told};
use crate::page::{self, Page, Tickets};
use crate::text_fields::TextFields;

#[cfg(any(test, feature = "debug-probes"))]
pub use self::sample::Sample;
#[cfg(not(any(test, feature = "debug-probes")))]
pub use self::viewer_build::Sample;
pub use crate::profile_editor_page::Draw;

pub type Event = page::Event<signin_content::Event, Call>;
pub type Step = page::Step<Draw, Call>;

#[derive(Clone, Debug, Default)]
pub struct Start {
    pub opens: Opens,
    /// With made-up servers, of which none is asked anything (debug server).
    pub sample: Option<Sample>,
}

/// What the page is opened for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Opens {
    /// To type an address: there is no server yet, or the viewer adds one.
    #[default]
    Address,
    /// The same, but nothing can be added: the list of servers can't be read, and must not be replaced.
    UnreadableList,
    /// To sign in to the open server.
    Login,
    /// The same, after the server ended the login.
    Expired,
    /// The same, from a page about accounts, which Back leads to.
    Account,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Screen {
    #[default]
    Address,
    Code,
    Password,
}

/// The texts that stay when their field leaves the screen. A password doesn't.
#[derive(Default)]
struct KeptTexts {
    address: String,
    port: String,
    username: String,
}

#[derive(Default)]
pub struct SignInPage {
    start: Start,
    saved: SavedServerState,
    device: Arc<SignInDevice>,
    /// What the server that is open calls itself, as far as this Xbox remembers it.
    known_name: Option<String>,
    can_go_back: bool,
    /// The viewer's accent for marks.
    accent: u32,
    /// The server ended the login: the page says so until the viewer goes to another server.
    is_expired: bool,

    screen: Screen,
    address: AddressForm,
    /// The server that the viewer signs in to; None before there is one.
    login: Option<ServerLogin>,
    password: PasswordForm,
    /// The host was asked for something that this page ends with, or goes on after.
    awaits_host: bool,

    at: At,
    /// The controls of each drawn item.
    places: Vec<Vec<At>>,
    fields: TextFields,
    texts: KeptTexts,
    has_host_focus: bool,
    /// What the host was told last.
    title: String,
    shows_back: Option<bool>,

    /// Unix seconds.
    now: i64,
    tickets: Tickets,
    is_open: bool,
    steps: Vec<Step>,
}

impl SignInPage {
    pub fn new(start: Start) -> Self {
        Self {
            is_expired: start.opens == Opens::Expired,
            start,
            ..Self::default()
        }
    }

    // ---- On and off the screen

    fn open(&mut self, attach: Attach) {
        self.is_open = attach.current;
        self.saved = attach.saved.unwrap_or_default();
        let sign_in = attach.sign_in.unwrap_or_default();
        self.device = Arc::new(sign_in.device);
        self.known_name = sign_in.server_name;
        self.can_go_back = attach.can_go_back;
        self.accent = attach.look.accent;
        if !self.is_open {
            return;
        }
        // The drawn page is a new one, also when this one was there before.
        self.title.clear();
        self.shows_back = None;
        self.places.clear();
        self.awaits_host = false;
        if let Some(sample) = self.start.sample {
            self.open_sample(sample);
            return;
        }
        match (self.start.opens, self.open_server()) {
            (Opens::UnreadableList, _) => self.block_address(),
            (Opens::Address, _) | (_, None) => self.open_address("", None),
            (_, Some(server)) => self.sign_in_or_ask(server),
        }
    }

    fn open_server(&self) -> Option<String> {
        let open = self.saved.active_server_id.as_deref()?;
        let mut servers = self.saved.entries.iter();
        Some(servers.find(|server| server.id == open)?.url.clone())
    }

    /// Nothing that was typed or asked for stays.
    fn close(&mut self) {
        self.stop_connecting();
        self.end_login();
        self.fields.leave();
        self.password = PasswordForm::default();
        self.address.found.clear();
        // It ends with the visit.
        self.address.is_searching = false;
        self.has_host_focus = false;
        self.is_open = false;
    }

    fn is_sample(&self) -> bool {
        self.start.sample.is_some()
    }

    // ---- What the viewer does

    fn choose(&mut self, at: At) {
        if self.awaits_host || self.address.asks_for_consent() {
            return;
        }
        self.at = at;
        match at {
            // The field takes a press itself, unless it can't.
            At::Address | At::Port | At::Username | At::Password => {
                self.follow_focus();
                self.fields.open_keyboard(&mut self.steps);
            }
            At::Connect => self.connect(),
            At::Advanced => self.toggle_advanced(),
            At::Scheme(scheme) => self.choose_scheme(scheme),
            At::Nearby(index) => self.connect_nearby(index),
            At::Reveal => self.toggle_reveal(),
            At::NewCode => self.ask_for_new_code(),
            At::PasswordPage => self.choose_password(),
            At::SignIn => self.send_password(),
            At::ChangeServer => self.change_server(),
        }
    }

    fn on_field(&mut self, notice: Notice) {
        self.fields.hear(&notice, &mut self.steps);
        match notice {
            Notice::Text { id, text } => self.typed(&id, text),
            Notice::Submit { id } => match id.as_str() {
                USERNAME => {
                    let stays = self.fields.is_keyboard_the_controllers();
                    self.focus_at(At::Password);
                    if stays {
                        self.fields.open_keyboard(&mut self.steps);
                    } else {
                        self.fields.close_keyboard(&mut self.steps);
                    }
                }
                PASSWORD if self.can_send_password() => self.send_password(),
                ADDRESS | PORT => self.connect(),
                _ => {}
            },
            Notice::Keyboard { .. } => {}
        }
    }

    fn typed(&mut self, id: &str, text: String) {
        match id {
            ADDRESS => self.texts.address = text,
            PORT => self.texts.port = text,
            USERNAME => self.texts.username = text,
            _ => {}
        }
        match id {
            ADDRESS | PORT => self.address.error = None,
            _ => self.password.error = None,
        }
        self.show();
    }

    /// What is on its way or above the page goes first, then the page itself.
    fn go_back(&mut self) {
        if self.fields.is_keyboard_up() {
            self.fields.close_keyboard(&mut self.steps);
        } else if self.is_connecting() {
            self.stop_connecting();
            self.focus_at(At::Connect);
        } else if self.has_code_behind() {
            self.leave_password();
        } else if self.goes_back() {
            self.ask(Request::GoBack);
        } else {
            self.ask(Request::LeaveApp);
        }
    }

    /// The code page is behind the password's, unless the server has no codes.
    fn has_code_behind(&self) -> bool {
        self.screen == Screen::Password && !self.is_password_only()
    }

    /// Back leads to the page behind this one.
    fn goes_back(&self) -> bool {
        let is_first = self.screen == Screen::Address || self.start.opens == Opens::Account;
        self.is_sample() || (is_first && self.can_go_back)
    }

    // ---- What the host tells

    fn told(&mut self, told: Told) {
        match told {
            Told::Look(look) => {
                self.accent = look.accent;
                self.show();
            }
            Told::Saved(saved) => self.saved = *saved,
            Told::ServersFound { servers } => self.take_found(servers),
            Told::ServerReady(server) => self.server_ready(server),
            Told::ServerRefused => self.server_refused(),
            Told::SignInKept { is_kept } => self.take_kept(is_kept),
            Told::Confirmed => self.consented(),
            Told::Dismissed => self.refused_consent(),
            Told::FieldText { text } => {
                let typed = self.fields.take_from_reader(text, &mut self.steps);
                typed.into_iter().for_each(|typed| self.on_field(typed));
            }
            // An answer to the question is about to come.
            Told::RestoreFocus if self.address.asks_for_consent() => self.focus_after_consent(),
            Told::Entered | Told::RestoreFocus => self.focus_start(),
            _ => {}
        }
    }

    fn answered(&mut self, call: Call, answer: Result<Answer, ApiError>) {
        // Its server is another one by now, or the viewer left.
        if matches!(answer, Err(ApiError::Stopped)) {
            return;
        }
        match call.task {
            Task::Setup(_) | Task::Name => self.probed(call.ticket, answer),
            Task::Branding | Task::Options | Task::Capability => {
                self.server_said(call.ticket, call.task, answer);
            }
            Task::StartCode | Task::Poll(_) => self.paired(call.ticket, call.task, answer),
            Task::Password(_) => self.password_answered(call.ticket, answer),
            Task::Withdraw(_) => {}
        }
    }

    // ---- Steps

    fn call(&mut self, task: Task, server: &str, ticket: u64) {
        self.steps.push(Step::Call(Call {
            task,
            server: server.to_owned(),
            device: Arc::clone(&self.device),
            ticket,
        }));
    }

    fn ask(&mut self, request: Request) {
        self.steps.push(Step::Ask(request));
    }

    fn draw(&mut self, draw: Draw) {
        self.steps.push(Step::Draw(draw));
    }
}

impl Page for SignInPage {
    type Drawn = signin_content::Event;
    type Draw = Draw;
    type Call = Call;

    fn own_bar(&self) -> Option<bool> {
        Some(false)
    }

    fn clock(&mut self, now: i64) {
        self.now = now;
    }

    fn step(&mut self, event: Event) -> Vec<Step> {
        use signin_content::Event as Drawn;
        match event {
            Event::Open { attach, .. } => self.open(*attach),
            Event::Close => self.close(),
            Event::HostFocus(has_focus) => {
                self.has_host_focus = has_focus;
                if self.is_open {
                    self.follow_focus();
                }
            }
            _ if !self.is_open => {}
            Event::Answered { call, answer } => self.answered(call, answer),
            Event::Drawn { event, .. } => match event {
                Drawn::Chosen(item, index) => {
                    if let Some(at) = self.at_place(item, index) {
                        self.choose(at);
                    }
                }
                Drawn::Focus(item, index, name) => self.moved(item, index, name),
                // Its place is asked for whenever something changes.
                Drawn::ChoiceFocus(..) | Drawn::ChoiceChosen(_) => {}
            },
            Event::TimeUp { ticket, .. } => self.look_at_code(ticket),
            Event::Told(told) => self.told(told),
            Event::Field(notice) => self.on_field(notice),
            Event::Outdated => {}
        }
        std::mem::take(&mut self.steps)
    }

    /// Back has the same meaning on every control.
    fn takes_back(&self) -> bool {
        true
    }

    fn key_beside(&mut self, key: Action) -> Option<Vec<Step>> {
        if key != Action::Back {
            return None;
        }
        self.go_back();
        Some(std::mem::take(&mut self.steps))
    }

    fn describe(&self) -> String {
        self.description_for_debugging()
    }
}

#[cfg(test)]
mod tests;
