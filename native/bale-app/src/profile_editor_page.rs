//! New profile and Edit profile (ui-pages.md B.2 item 10; TvCreateProfileViewModel.kt, TvEditProfileViewModel.kt): the form,
//! in the look of the sign-in pages. What is filled in is the household's form (bale_core::household); while its picture is
//! chosen on a page of its own, the household keeps it.

mod choices;
mod save;
mod show;

use std::sync::Arc;
use std::time::Duration;

use bale_core::api::{Api, ApiError};
use bale_core::catalog::address::Address;
use bale_core::household::{
    CreateArguments, DeleteArguments, Household, Libraries, Member, Members, PinArguments,
    ProfileForm, UpdateArguments,
};
use bale_core::session_memory::Memory;
use serde::Deserialize;
use ui::input::Action;
use ui::settings_content::ChoiceData;
use ui::signin_content::{self, Content};
use ui::text_entry::Notice;

use self::choices::Choice;
use self::save::Renewal;
use crate::failure_text::profile_failure_text;
use crate::host::{Attach, Request, Told};
use crate::page::{self, Page, Tickets};
use crate::profile_faces::is_stopped;
use crate::text_fields::{Text, TextFields};

pub type Event = page::Event<signin_content::Event, Call>;
pub type Step = page::Step<Draw, Call>;

/// The name field's id.
const NAME: &str = "name";
/// The calls that check a PIN ([`page::Call::group`]).
const CHECK: u8 = 0;
/// The timer that runs while the name is typed.
const TYPING: u8 = 0;
/// The picture can depend on the name (Initials): it is loaded once typing pauses, not for each letter.
const TYPING_PAUSE: Duration = Duration::from_millis(500);

#[derive(Clone, Debug, Default, Deserialize)]
pub struct Start {
    /// The id of the profile to change; None: a new one.
    pub profile: Option<String>,
    /// Of a made-up household, of which nothing is sent or kept (debug server).
    #[serde(default, rename = "sample")]
    pub is_sample: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Draw {
    Content(Box<Content>),
    /// Focus on this item's control.
    Focus {
        item: usize,
        index: usize,
    },
    /// The choices of a row, over the page.
    OpenChoice(ChoiceData),
    /// What is checked in the open choices.
    Check(Vec<usize>),
    CloseChoice,
}

pub enum Task {
    Libraries,
    Profiles,
    CheckPin(PinArguments),
    Create(CreateArguments),
    Update(UpdateArguments),
    Delete(DeleteArguments),
}

/// A call about the household, which it is part of.
pub struct Call {
    task: Task,
    household: Arc<Household>,
    ticket: u64,
}

pub enum Answer {
    Libraries(Libraries),
    Profiles(Members),
    /// The proof that the PIN is right; None: it isn't.
    Pin(Option<Text>),
    Saved(Box<Member>),
    Deleted,
}

impl page::Call for Call {
    type Answer = Answer;

    fn name(&self) -> &'static str {
        match self.task {
            Task::Libraries => "profile libraries",
            Task::Profiles => "profiles",
            Task::CheckPin(_) => "profile pin",
            Task::Create(_) | Task::Update(_) => "profile save",
            Task::Delete(_) => "profile delete",
        }
    }

    fn make(&self, api: Api, _: &Memory) -> Result<Answer, ApiError> {
        let household = &self.household;
        let saved = |member| Answer::Saved(Box::new(member));
        match &self.task {
            Task::Libraries => household.libraries(api).map(Answer::Libraries),
            Task::Profiles => household.read(api).map(Answer::Profiles),
            Task::CheckPin(pin) => {
                let proof = household.check_pin(api, pin)?;
                Ok(Answer::Pin(proof.map(Text)))
            }
            Task::Create(profile) => household.create(api, profile).map(saved),
            Task::Update(change) => household.update(api, change).map(saved),
            Task::Delete(profile) => household.delete(api, profile).map(|()| Answer::Deleted),
        }
    }

    fn group(&self) -> Option<u8> {
        matches!(self.task, Task::CheckPin(_)).then_some(CHECK)
    }
}

/// A control of the page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum At {
    #[default]
    Name,
    Pin,
    Kids,
    Rating,
    Libraries,
    Save,
    Delete,
    ChangePicture,
}

/// What lies over the page and has the keys.
#[derive(Default)]
enum Over {
    #[default]
    Nothing,
    Choice(Choice),
    /// The pad that takes the profile's PIN.
    NewPin,
    /// Whether to delete the profile.
    Question,
    /// The pad that takes the primary profile's PIN once more, for a write that the server refused without it.
    Renewal(Box<Renewal>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Busy {
    Saving,
    Deleting,
}

pub struct ProfileEditorPage {
    start: Start,
    household: Arc<Household>,
    /// The profile that is changed, as the picker or the server had it.
    member: Option<Member>,
    form: ProfileForm,
    /// Its picture, as of the last pause in typing.
    picture: Option<Address>,
    /// The key of the picture that the drawn page was given in this visit.
    shown_picture: Option<String>,
    /// The account's profiles, once they are read: no two have the same name.
    members: Members,
    /// Nothing can be filled in before the profile is read.
    is_loading: bool,

    libraries: Option<Libraries>,
    libraries_error: Option<String>,
    /// The read of the libraries on its way.
    reading_libraries: Option<u64>,
    reading_profiles: Option<u64>,

    at: At,
    fields: TextFields,
    has_host_focus: bool,
    over: Over,
    busy: Option<Busy>,
    /// The save or the deletion on its way.
    writing: Option<u64>,
    /// The primary profile's PIN was given for it: a second refusal counts.
    is_renewed: bool,
    /// It takes the place of the focused row's description until something changes.
    error: Option<String>,
    /// The pause in typing that the picture waits for.
    pause: Option<u64>,

    tickets: Tickets,
    has_been_open: bool,
    is_open: bool,
    /// The page goes back to the picker, or on to the picture: who manages the profiles goes on.
    keeps_managing: bool,
    steps: Vec<Step>,
}

impl ProfileEditorPage {
    pub fn new(start: Start, household: Arc<Household>) -> Self {
        Self {
            start,
            household,
            member: None,
            form: ProfileForm::default(),
            picture: None,
            shown_picture: None,
            members: Members::default(),
            is_loading: false,
            libraries: None,
            libraries_error: None,
            reading_libraries: None,
            reading_profiles: None,
            at: At::Name,
            fields: TextFields::default(),
            has_host_focus: false,
            over: Over::Nothing,
            busy: None,
            writing: None,
            is_renewed: false,
            error: None,
            pause: None,
            tickets: Tickets::default(),
            has_been_open: false,
            is_open: false,
            keeps_managing: false,
            steps: Vec::new(),
        }
    }

    // ---- On and off the screen

    fn open(&mut self, attach: &Attach) {
        self.is_open = attach.current;
        self.ask(Request::Page {
            title: self.title().to_owned(),
        });
        if !attach.current {
            return;
        }
        let is_returning = std::mem::replace(&mut self.has_been_open, true);
        self.keeps_managing = false;
        // Back from the choice of a picture keeps what was filled in.
        let draft = self.household.take_draft().filter(|_| is_returning);
        let has_draft = draft.is_some();
        if let Some(id) = &self.start.profile {
            // As the picker had it, until it is read.
            let known = self.household.members().by_id(id).cloned();
            self.member = known.or(self.member.take());
        }
        self.form = draft.unwrap_or_else(|| self.form_of_member());
        self.members = Members::default();
        self.libraries = None;
        self.libraries_error = None;
        self.error = None;
        self.busy = None;
        self.is_loading = self.start.profile.is_some() && !has_draft;
        self.at = match has_draft {
            true => At::ChangePicture,
            false => At::Name,
        };
        self.fill_in();
        self.read_libraries();
        let ticket = self.tickets.issue();
        self.reading_profiles = Some(ticket);
        self.call(Task::Profiles, ticket);
        self.show();
        self.focus();
    }

    fn close(&mut self) {
        self.is_open = false;
        self.over = Over::Nothing;
        self.reading_libraries = None;
        self.reading_profiles = None;
        self.writing = None;
        self.pause = None;
        self.shown_picture = None;
        self.fields.leave();
        self.has_host_focus = false;
        if !self.keeps_managing {
            self.household.end_managing();
        }
    }

    fn form_of_member(&self) -> ProfileForm {
        let member = self.member.as_ref();
        member.map_or_else(ProfileForm::default, ProfileForm::of)
    }

    /// Puts the form on the page.
    fn fill_in(&mut self) {
        self.define_field();
        let name = self.form.name.clone();
        self.fields.put(NAME, &name, &mut self.steps);
        self.pause = None;
        self.picture = self.form.picture();
    }

    fn is_editing(&self) -> bool {
        self.start.profile.is_some()
    }

    fn can_delete(&self) -> bool {
        self.member.as_ref().is_some_and(Member::can_be_deleted)
    }

    // ---- Reading

    fn read_libraries(&mut self) {
        if self.reading_libraries.is_some() {
            return;
        }
        let ticket = self.tickets.issue();
        self.reading_libraries = Some(ticket);
        self.call(Task::Libraries, ticket);
        self.show();
    }

    fn answered(&mut self, call: Call, answer: Result<Answer, ApiError>) {
        let ticket = Some(call.ticket);
        match call.task {
            Task::Libraries if self.reading_libraries == ticket => {
                self.reading_libraries = None;
                self.take_libraries(answer);
            }
            Task::Profiles if self.reading_profiles == ticket => {
                self.reading_profiles = None;
                self.take_profiles(answer);
            }
            Task::CheckPin(_) => self.proven(call.ticket, answer),
            Task::Create(_) | Task::Update(_) | Task::Delete(_) if self.writing == ticket => {
                self.writing = None;
                self.written(call.task, answer);
            }
            _ => {}
        }
    }

    fn take_libraries(&mut self, answer: Result<Answer, ApiError>) {
        match answer {
            Ok(Answer::Libraries(libraries)) => {
                self.libraries = Some(libraries);
                self.libraries_error = None;
            }
            Err(error) if !is_stopped(&error) => {
                let text = profile_failure_text(&error, "Failed to load libraries");
                self.libraries_error = Some(text);
            }
            _ => {}
        }
        self.show();
    }

    /// Whoever adds a profile, or comes back to what is filled in, needs the others only for their names, and the server
    /// checks those too.
    fn take_profiles(&mut self, answer: Result<Answer, ApiError>) {
        let is_awaited = std::mem::take(&mut self.is_loading);
        match answer {
            Ok(Answer::Profiles(members)) => {
                self.members = members;
                if is_awaited {
                    self.take_member();
                }
            }
            Err(error) if is_awaited && !is_stopped(&error) => {
                let text = profile_failure_text(&error, "Failed to load profile");
                self.error = Some(text);
            }
            _ => {}
        }
        if is_awaited {
            self.show();
            self.focus();
        }
    }

    /// The profile as the server has it now.
    fn take_member(&mut self) {
        let id = self.start.profile.as_deref().unwrap_or_default();
        match self.members.by_id(id).cloned() {
            Some(member) => {
                self.member = Some(member);
                self.form = self.form_of_member();
                self.fill_in();
            }
            None => self.error = Some("Profile not found".to_owned()),
        }
    }

    // ---- What the viewer does

    /// The page takes a press: nothing lies over it, and nothing is on its way that it waits for.
    fn is_usable(&self) -> bool {
        matches!(self.over, Over::Nothing) && !self.is_loading
    }

    fn choose(&mut self, at: At) {
        if !self.is_usable() {
            return;
        }
        self.at = at;
        if self.busy.is_some() {
            self.show();
            return;
        }
        match at {
            // The field takes a press itself, unless it can't.
            At::Name => {
                self.follow_focus();
                self.fields.open_keyboard(&mut self.steps);
            }
            At::Pin => self.choose_pin(),
            At::Kids => {
                let is_child = self.form.access.is_child();
                self.form.access.set_child(!is_child);
                self.error = None;
            }
            At::Rating => self.choose_rating(),
            At::Libraries => self.choose_libraries(),
            At::Save => self.save(),
            At::Delete => self.ask_to_delete(),
            At::ChangePicture => {
                self.household.keep_draft(self.form.clone());
                self.keeps_managing = true;
                self.ask(Request::ChoosePicture);
            }
        }
        self.show();
    }

    fn on_field(&mut self, notice: Notice) {
        self.fields.hear(&notice, &mut self.steps);
        match notice {
            Notice::Text { text, .. } => {
                text.trim().clone_into(&mut self.form.name);
                self.error = None;
                let ticket = self.tickets.issue();
                self.pause = Some(ticket);
                self.steps.push(Step::Wait {
                    timer: TYPING,
                    ticket,
                    after: TYPING_PAUSE,
                });
                self.show();
            }
            // The name stays as it is typed.
            Notice::Submit { .. } => self.fields.close_keyboard(&mut self.steps),
            Notice::Keyboard { .. } => {}
        }
    }

    /// What is above the page goes first. A deletion that is on its way keeps the page; a save doesn't.
    fn go_back(&mut self) {
        if self.fields.is_keyboard_up() {
            self.fields.close_keyboard(&mut self.steps);
            return;
        }
        match self.over {
            Over::Choice(_) => self.close_choice(),
            Over::Nothing if self.busy != Some(Busy::Deleting) => self.return_to_picker(),
            _ => {}
        }
    }

    fn return_to_picker(&mut self) {
        self.keeps_managing = true;
        self.ask(Request::GoBack);
    }

    // ---- Where focus is

    /// The drawn page says that focus is there. A row whose value changed says so too.
    fn moved(&mut self, item: usize, index: usize, name: String) {
        let Some(at) = self.at_place(item, index) else {
            return;
        };
        if matches!(self.over, Over::Choice(_)) {
            return;
        }
        self.at = at;
        self.follow_focus();
        // The field says itself what is in it.
        if at != At::Name {
            self.ask(Request::Focused { index: None, name });
        }
        self.show();
    }

    /// Typing goes to the name while focus is there.
    fn follow_focus(&mut self) {
        let is_typed = self.has_host_focus && self.at == At::Name;
        self.fields.focus(is_typed.then_some(NAME), &mut self.steps);
    }

    /// Puts focus where it was last, unless something lies over the page.
    fn focus(&mut self) {
        match self.over {
            Over::Nothing => {
                let (item, index) = self.place(self.at);
                self.draw(Draw::Focus { item, index });
            }
            // It has the keys of the page.
            Over::Choice(_) => {}
            _ => return,
        }
        self.ask(Request::FocusPage);
    }

    fn focus_at(&mut self, at: At) {
        self.over = Over::Nothing;
        self.at = at;
        self.show();
        self.focus();
    }

    // ---- What the host tells

    fn told(&mut self, told: Told) {
        match told {
            Told::Pin { digits } => self.take_pin(digits),
            Told::PinLeft => self.leave_pad(),
            Told::Confirmed if matches!(self.over, Over::Question) => self.delete(),
            Told::Dismissed if matches!(self.over, Over::Question) => {
                self.over = Over::Nothing;
                self.focus();
            }
            Told::FieldText { text } => {
                let typed = self.fields.take_from_reader(text, &mut self.steps);
                typed.into_iter().for_each(|typed| self.on_field(typed));
            }
            Told::Entered | Told::RestoreFocus => self.focus(),
            _ => {}
        }
    }

    fn call(&mut self, task: Task, ticket: u64) {
        self.steps.push(Step::Call(Call {
            task,
            household: Arc::clone(&self.household),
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

impl Page for ProfileEditorPage {
    type Drawn = signin_content::Event;
    type Draw = Draw;
    type Call = Call;

    fn own_bar(&self) -> Option<bool> {
        Some(true)
    }

    fn step(&mut self, event: Event) -> Vec<Step> {
        use signin_content::Event as Drawn;
        match event {
            Event::Open { attach, .. } => self.open(&attach),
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
                Drawn::ChoiceFocus(_, name) if matches!(self.over, Over::Choice(_)) => {
                    self.ask(Request::Focused { index: None, name });
                }
                Drawn::ChoiceChosen(index) => self.chosen(index),
                // Its place is asked for whenever something changes.
                Drawn::ChoiceFocus(..) => {}
            },
            Event::TimeUp { ticket, .. } if self.pause == Some(ticket) => {
                self.pause = None;
                self.picture = self.form.picture();
                self.show();
            }
            Event::Told(told) => self.told(told),
            Event::Field(notice) => self.on_field(notice),
            Event::TimeUp { .. } | Event::Outdated => {}
        }
        std::mem::take(&mut self.steps)
    }

    fn leave(&mut self, key: Action) -> Option<Vec<Step>> {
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
