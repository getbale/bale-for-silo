//! Who's watching and Manage profiles (ui-pages.md B.2 item 10; TvProfileSelectionViewModel.kt, TvProfileSelectionScreen.kt):
//! the account's profiles, with the buttons under them. Who may change them is the household's (bale_core::household); the
//! PIN pad, the questions and the choice itself are the host's.

mod pin;
mod show;

use std::sync::Arc;

use bale_core::api::{Api, ApiError};
use bale_core::household::{Household, Member, Members, PinArguments};
use bale_core::session_memory::Memory;
use ui::input;
use ui::profiles::At;
use ui::profiles_content;

use self::pin::Pad;
use crate::failure_text::profile_failure_text;
use crate::host::{Attach, Cover, LastViewer, Request, Setting, Told};
use crate::page::{self, Page, Tickets};
use crate::profile_faces::{is_stopped, viewer};
use crate::text_fields::Text;

pub use self::show::Draw;

pub type Event = page::Event<profiles_content::Event, Call>;
pub type Step = page::Step<Draw, Call>;

/// What a screen reader calls the page, whatever its title says.
pub const TITLE: &str = "Who's watching?";

/// The calls that check a PIN ([`page::Call::group`]).
const CHECK: u8 = 0;

#[derive(Clone, Copy, Debug, Default)]
pub struct Start {
    /// The viewer chose to add a profile: that comes first.
    pub adds: bool,
    /// Made-up profiles, of which nothing is sent or kept (debug server).
    pub is_sample: bool,
    /// With the PIN pad of the first profile that has one (debug server).
    pub opens_pad: bool,
}

pub enum Call {
    Profiles {
        household: Arc<Household>,
        ticket: u64,
    },
    CheckPin {
        household: Arc<Household>,
        pin: PinArguments,
        ticket: u64,
    },
}

pub enum Answer {
    Profiles(Members),
    /// The proof that the PIN is right; None: it isn't.
    Pin(Option<Text>),
}

impl page::Call for Call {
    type Answer = Answer;

    fn name(&self) -> &'static str {
        match self {
            Self::Profiles { .. } => "profiles",
            Self::CheckPin { .. } => "profile pin",
        }
    }

    fn make(&self, api: Api, _: &Memory) -> Result<Answer, ApiError> {
        match self {
            Self::Profiles { household, .. } => household.read(api).map(Answer::Profiles),
            Self::CheckPin { household, pin, .. } => {
                let proof = household.check_pin(api, pin)?;
                Ok(Answer::Pin(proof.map(Text)))
            }
        }
    }

    fn group(&self) -> Option<u8> {
        match self {
            Self::Profiles { .. } => None,
            Self::CheckPin { .. } => Some(CHECK),
        }
    }
}

/// A tile of the page; None: the one that adds a profile.
type Tile = Option<Member>;

/// What a tile is known by when the tiles are made anew: its profile's id.
type Key = Option<String>;

fn key(tile: &Tile) -> Key {
    tile.as_ref().and_then(|member| member.profile.id.clone())
}

/// A button under the profiles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Manage,
    ChangeAccount,
    SignOut,
    Done,
}

/// The viewer's part of what is on its way.
#[derive(Default)]
enum Waits {
    #[default]
    Nothing,
    Pad(Box<Pad>),
    /// For whether Bale is to open this profile when it starts. With the proof of its PIN.
    Offer {
        chosen: Box<Member>,
        proof: Option<Text>,
    },
    /// The page is about to go.
    Leaving,
    /// The host looks whether the page can go.
    Asking,
}

pub struct ProfilesPage {
    start: Start,
    household: Arc<Household>,
    last_viewer: LastViewer,
    members: Members,
    tiles: Vec<Tile>,
    actions: Vec<Action>,
    /// The read on its way.
    reading: Option<u64>,
    error: Option<String>,
    /// The list couldn't be read, and may be the next time.
    can_pass: bool,
    tickets: Tickets,
    waits: Waits,

    /// Where focus is, or was: among the buttons, or on the last tile.
    is_on_buttons: bool,
    last_tile: usize,
    last_action: Option<Action>,
    /// The tile that a profile was filled in from: focus comes back to it.
    return_to: Option<Key>,
    /// Add began to manage the profiles, and that ends with it.
    add_ends_managing: bool,
    /// A profile is being filled in: that needs the primary profile's proof after the page has left.
    is_editing: bool,

    has_been_open: bool,
    has_listed: bool,
    /// The page was on screen before, and comes back.
    is_returning: bool,
    is_open: bool,
    /// What the host was told in this visit: what stands in the page's place, and whether its bar has a button.
    cover: Option<Cover>,
    has_back_button: Option<bool>,
    steps: Vec<Step>,
}

impl ProfilesPage {
    pub fn new(start: Start, household: Arc<Household>) -> Self {
        Self {
            start,
            household,
            last_viewer: LastViewer::default(),
            members: Members::default(),
            tiles: Vec::new(),
            actions: vec![Action::ChangeAccount, Action::SignOut],
            reading: None,
            error: None,
            can_pass: false,
            tickets: Tickets::default(),
            waits: Waits::Nothing,
            is_on_buttons: false,
            last_tile: 0,
            last_action: None,
            return_to: None,
            add_ends_managing: false,
            is_editing: false,
            has_been_open: false,
            has_listed: false,
            is_returning: false,
            is_open: false,
            cover: None,
            has_back_button: None,
            steps: Vec::new(),
        }
    }

    // ---- On and off the screen

    fn open(&mut self, attach: Attach) {
        self.is_open = attach.current;
        self.ask(Request::Page {
            title: TITLE.to_owned(),
        });
        if !attach.current {
            return;
        }
        self.last_viewer = attach.last_viewer.unwrap_or_default();
        self.is_returning = std::mem::replace(&mut self.has_been_open, true);
        self.is_editing = false;
        self.cover = None;
        self.has_back_button = None;
        if std::mem::take(&mut self.add_ends_managing) {
            self.household.end_managing();
        }
        if self.is_returning {
            // The new list may still put focus on it.
            let back = self.return_to.clone();
            self.rebuild(true);
            self.return_to = back;
        } else {
            // As the account had them last: another choice of a profile starts with them.
            self.members = self.household.members();
            if !self.members.all.is_empty() {
                self.rebuild(false);
            }
        }
        self.read();
        if !self.tiles.is_empty() {
            self.focus();
        }
    }

    fn close(&mut self) {
        self.is_open = false;
        self.reading = None;
        self.waits = Waits::Nothing;
        if !self.is_editing {
            self.household.end_managing();
        }
    }

    /// The viewer can choose something.
    fn is_usable(&self) -> bool {
        self.is_open && matches!(self.waits, Waits::Nothing)
    }

    fn read(&mut self) {
        let ticket = self.tickets.issue();
        self.reading = Some(ticket);
        self.error = None;
        self.can_pass = false;
        self.show();
        self.steps.push(Step::Call(Call::Profiles {
            household: Arc::clone(&self.household),
            ticket,
        }));
    }

    fn answered(&mut self, call: Call, answer: Result<Answer, ApiError>) {
        match call {
            Call::Profiles { ticket, .. } => {
                if self.is_open && self.reading == Some(ticket) {
                    self.reading = None;
                    self.listed(answer);
                }
            }
            Call::CheckPin { ticket, .. } => self.checked(ticket, answer),
        }
    }

    fn listed(&mut self, answer: Result<Answer, ApiError>) {
        let members = match answer {
            Ok(Answer::Profiles(members)) => members,
            Ok(_) => return,
            Err(error) if is_stopped(&error) => return,
            Err(error) => {
                self.can_pass = error.can_pass();
                self.fail(profile_failure_text(&error, "Failed to load profiles"));
                return;
            }
        };
        self.members = members;
        let is_first = !std::mem::replace(&mut self.has_listed, true);
        if !self.start.is_sample {
            let count = self.members.all.len();
            self.ask(Request::ProfileCount { count });
        }
        self.rebuild(self.is_returning);
        self.show();
        self.focus();
        if self.last_viewer.reads_account && !self.start.is_sample {
            self.ask(Request::ReadAccount);
        }
        if is_first {
            self.begin();
        }
    }

    /// What the page was opened for, once it has the profiles.
    fn begin(&mut self) {
        if self.start.adds && self.is_usable() && !self.members.all.is_empty() {
            if self.members.has_room() {
                self.add();
            }
        } else if self.start.opens_pad {
            let locked = self.members.all.iter().find(|member| member.has_pin());
            if let Some(locked) = locked.cloned() {
                self.household.end_managing();
                self.rebuild(false);
                self.show();
                self.open_pad(locked, None);
            }
        }
    }

    /// Something went wrong: on a page of its own while there is nothing else, else on a line under the profiles.
    fn fail(&mut self, error: String) {
        self.error = Some(error);
        self.show();
    }

    // ---- The tiles, and where focus is

    /// Makes the tiles and the buttons of what is known now. `restore`: focus stays where it was, or comes back to the
    /// profile that was filled in; else it goes to the profile that was open last, as tvOS's defaultPickerFocus.
    fn rebuild(&mut self, restore: bool) {
        let before = self.tiles.get(self.last_tile).map(key);
        let can_manage = self.members.primary().is_some();
        if !can_manage {
            self.household.end_managing();
        }
        let is_managed = self.household.is_managed();
        self.tiles = self.members.all.iter().cloned().map(Some).collect();
        if can_manage && !is_managed && self.members.has_room() {
            self.tiles.push(None);
        }
        // Whoever manages the profiles has nothing to do but that (ui-pages.md B.2 item 10).
        self.actions = match (is_managed, can_manage) {
            (true, _) => vec![Action::Done],
            (false, true) => vec![Action::Manage, Action::ChangeAccount, Action::SignOut],
            (false, false) => vec![Action::ChangeAccount, Action::SignOut],
        };
        let back = self.return_to.take().filter(|_| restore);
        let is_back = back.is_some();
        let wanted = match (back, restore) {
            (Some(back), _) => Some(back),
            (None, true) => before,
            (None, false) if self.start.is_sample => None,
            (None, false) => self.last_viewer.profile.clone().map(Some),
        };
        let index = wanted.and_then(|wanted| self.tile_of(&wanted));
        if is_back && index.is_some() {
            self.is_on_buttons = false;
        }
        let last = self.tiles.len().saturating_sub(1);
        self.last_tile = index.unwrap_or(self.last_tile.min(last));
    }

    fn tile_of(&self, wanted: &Key) -> Option<usize> {
        self.tiles.iter().position(|tile| key(tile) == *wanted)
    }

    /// Focus goes to this profile once it is put anywhere (TvProfileSelectionScreen.kt pinOpenedBy).
    fn return_to_profile(&mut self, member: &Member) {
        if let Some(index) = self.tile_of(&member.profile.id) {
            self.last_tile = index;
            self.is_on_buttons = false;
        }
    }

    /// The drawn page says that focus is there.
    fn moved(&mut self, at: At, name: String) {
        match at {
            At::Tile(tile) if tile < self.tiles.len() => {
                self.last_tile = tile;
                self.is_on_buttons = false;
            }
            At::Button(button) if button < self.actions.len() => {
                self.last_action = Some(self.actions[button]);
                self.is_on_buttons = true;
            }
            _ => {}
        }
        self.ask(Request::Focused { index: None, name });
    }

    // ---- What the viewer chooses

    fn choose(&mut self, at: At) {
        if !self.is_usable() {
            return;
        }
        match at {
            At::Tile(index) => {
                let Some(tile) = self.tiles.get(index).cloned() else {
                    return;
                };
                self.last_tile = index;
                match tile {
                    None => self.add(),
                    Some(member) => self.choose_profile(member),
                }
            }
            At::Button(index) => {
                let Some(&action) = self.actions.get(index) else {
                    return;
                };
                self.last_action = Some(action);
                self.press(action);
            }
        }
    }

    fn choose_profile(&mut self, member: Member) {
        if member.id().is_none() {
            return;
        }
        if self.household.is_managed() {
            self.edit(member.profile.id);
        } else if member.has_pin() {
            self.open_pad(member, None);
        } else {
            self.chosen(member, None);
        }
    }

    fn press(&mut self, action: Action) {
        match action {
            Action::Manage => self.manage(false),
            Action::Done => self.finish_managing(),
            #[cfg(any(test, feature = "debug-probes"))]
            Action::ChangeAccount if self.start.is_sample => {
                self.fail("Profile preview; signed-in server unchanged.".to_owned());
            }
            Action::ChangeAccount => self.ask(Request::ChangeAccount),
            #[cfg(any(test, feature = "debug-probes"))]
            Action::SignOut if self.start.is_sample => {
                self.fail("Profile preview; signed-in session unchanged.".to_owned());
            }
            Action::SignOut => self.ask(Request::SignOut),
        }
    }

    /// The profile is to be opened, and its PIN was right if it has one. Whether Bale does that when it starts is asked
    /// once, the first time (ui-pages.md B.2 item 10).
    fn chosen(&mut self, member: Member, proof: Option<Text>) {
        #[cfg(any(test, feature = "debug-probes"))]
        if self.start.is_sample {
            let name = member.name();
            self.fail(format!(
                "Preview selected {name}; signed-in profile unchanged."
            ));
            self.focus();
            return;
        }
        if !self.last_viewer.is_offer_open {
            self.open_profile(&member, proof);
            return;
        }
        self.ask(Request::Offer {
            title: format!("Open {} automatically?", member.name()),
            text: "Bale can skip Who's watching and open this profile when it starts on this TV. You can change this later in Settings.",
            accept: "Remember",
            decline: "Ask every time",
        });
        self.waits = Waits::Offer {
            chosen: Box::new(member),
            proof,
        };
    }

    fn answer_offer(&mut self, is_accepted: bool) {
        match std::mem::take(&mut self.waits) {
            Waits::Offer { chosen, proof } => {
                self.last_viewer.is_offer_open = false;
                self.ask(Request::SaveSetting {
                    setting: Setting::OpensLastProfile,
                    value: Some(is_accepted.to_string()),
                });
                self.open_profile(&chosen, proof);
            }
            waits => self.waits = waits,
        }
    }

    fn open_profile(&mut self, member: &Member, proof: Option<Text>) {
        self.waits = Waits::Leaving;
        self.ask(Request::OpenProfile {
            profile: viewer(member),
            proof,
        });
    }

    // ---- Managing the profiles

    /// Add from Who's watching has to manage the profiles first. Coming back ends that again.
    fn add(&mut self) {
        self.manage(true);
    }

    /// The primary profile manages the others, whatever the account may do on its server (TvProfileSelectionViewModel.kt).
    /// Its PIN comes first, if it has one.
    fn manage(&mut self, adds: bool) {
        let Some(primary) = self.members.primary().cloned() else {
            return;
        };
        // A cancelled Add leaves nothing behind for the managing that comes after it.
        self.add_ends_managing = adds && !self.household.is_managed();
        if !self.household.is_managed() && primary.has_pin() {
            self.open_pad(primary, Some(adds));
        } else if self.household.is_managed() || self.household.manage(&primary, None) {
            self.managing(adds);
        }
    }

    fn managing(&mut self, adds: bool) {
        self.rebuild(true);
        self.show();
        // Managing starts on the profiles.
        self.is_on_buttons = false;
        if adds {
            self.edit(None);
        } else {
            self.focus();
        }
    }

    /// `profile`: the one to change; None: a new one. Focus comes back to its tile, or to Add's.
    fn edit(&mut self, profile: Option<String>) {
        self.return_to = Some(profile.clone());
        self.is_editing = true;
        self.ask(Request::EditProfile { profile });
    }

    fn finish_managing(&mut self) {
        self.household.end_managing();
        self.rebuild(true);
        self.show();
        self.focus();
    }

    /// Back ends managing, as Done does. Else it goes back to the profile that a switch has closed, or out of Bale
    /// (ProfileSelectionView.swift).
    fn go_back(&mut self) {
        if !self.is_usable() {
            return;
        }
        if !self.is_covered() && self.household.is_managed() {
            self.finish_managing();
            return;
        }
        self.waits = Waits::Asking;
        self.ask(Request::LeaveProfiles);
    }

    // ---- What the host tells

    fn told(&mut self, told: Told) {
        match told {
            Told::Account { username } => {
                self.last_viewer.account = username;
                self.last_viewer.reads_account = false;
                self.show();
            }
            Told::Pin { digits } => self.check_pin(digits),
            Told::PinLeft => self.leave_pad(),
            Told::Confirmed => self.answer_offer(true),
            Told::Dismissed => self.answer_offer(false),
            Told::SigningOut => {
                self.reading = None;
                self.waits = Waits::Leaving;
            }
            Told::Stays => {
                if matches!(self.waits, Waits::Asking) {
                    self.waits = Waits::Nothing;
                }
            }
            Told::WarningRetry if self.is_usable() => {
                self.is_returning = false;
                self.read();
            }
            Told::ServerBack if self.is_usable() && self.can_pass => {
                // Focus stays where it is.
                self.is_returning = !self.tiles.is_empty();
                self.read();
            }
            Told::Entered | Told::RestoreFocus => self.focus(),
            _ => {}
        }
    }

    fn ask(&mut self, request: Request) {
        self.steps.push(Step::Ask(request));
    }
}

impl Page for ProfilesPage {
    type Drawn = profiles_content::Event;
    type Draw = Draw;
    type Call = Call;

    fn own_bar(&self) -> Option<bool> {
        Some(false)
    }

    /// The first time: later the profiles are there at once.
    fn starts_covered(&self) -> bool {
        !self.has_been_open
    }

    fn step(&mut self, event: Event) -> Vec<Step> {
        match event {
            Event::Open { attach, .. } => self.open(*attach),
            Event::Close => self.close(),
            Event::Answered { call, answer } => self.answered(call, answer),
            _ if !self.is_open => {}
            Event::Drawn { event, .. } => match event {
                profiles_content::Event::Chosen(at) => self.choose(at),
                profiles_content::Event::Focus(at, name) => self.moved(at, name),
                profiles_content::Event::Want(keys) => self.want(keys),
            },
            Event::Told(told) => self.told(told),
            Event::HostFocus(_) | Event::TimeUp { .. } | Event::Field(_) | Event::Outdated => {}
        }
        std::mem::take(&mut self.steps)
    }

    fn is_beside(&self) -> bool {
        self.is_covered()
    }

    /// Behind the start screen and the error is nothing to go to.
    fn key_beside(&mut self, key: input::Action) -> Option<Vec<Step>> {
        if key == input::Action::Back {
            self.go_back();
        }
        Some(std::mem::take(&mut self.steps))
    }

    fn leave(&mut self, key: input::Action) -> Option<Vec<Step>> {
        if key != input::Action::Back {
            return None;
        }
        self.go_back();
        Some(std::mem::take(&mut self.steps))
    }

    fn describe(&self) -> String {
        self.description()
    }
}

#[cfg(test)]
mod tests;
