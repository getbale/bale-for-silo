//! The way between Bale's pages (behavior-spec BK): where the app starts, what Back returns to, and which pages follow when
//! somebody signs in, out, or over to another profile, account or server.
//!
//! It is a state with one function, like a page: [`Navigation::step`]. What a page asks for that leads somewhere comes in as
//! an event, and which page is to be shown how comes out. The session is somebody else's ([`host::Host`]): a rule asks
//! it in the middle of a step, because what it says decides how the step goes on.

mod accounts;
mod back;
#[cfg(any(test, feature = "debug-probes"))]
mod debug;
pub mod host;
mod journal;
mod player;
mod profiles;
mod shell_pages;
mod sign_in;
mod sign_out;
mod start;
pub mod target;
mod titles;

use bale_core::track_preferences::PlayerTrackChoiceReturn;
use serde::Deserialize;

use self::host::{Call, Host, Viewer};
use self::journal::{Entry, Journal, Page};
use self::profiles::{ClosedProfile, Reopening};
use self::target::Target;
use crate::host::{PlayedSeries, Request, Told};
use crate::shell::root::Entry as RootEntry;

#[cfg(any(test, feature = "debug-probes"))]
pub use self::debug::Preview;

/// What happened.
#[derive(Debug, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Event {
    /// The app was started, or started again while it runs.
    Start,
    /// A page or the shell asks for something that leads somewhere ([`Navigation::takes`]).
    #[serde(skip)]
    Asked { page: u64, request: Box<Request> },
    /// The page is drawn, and has what the player left for it.
    #[serde(skip)]
    Opened { page: u64 },
    /// A fade is over: the whole screen's, or that of the page under the shell's bar.
    #[serde(skip)]
    Faded { is_under_bar: bool },
    /// The server ended the open login. The session has made sure that it was the open one, and that this comes once.
    #[serde(skip)]
    LoginOver,
    /// Bale isn't in the foreground any more: a switch of the profile can't be called off after that.
    #[serde(skip)]
    LeftForeground,
    /// The answer to [`Call::CheckClosedProfile`].
    #[serde(skip)]
    ClosedProfileChecked { is_valid: bool },
    /// The answer to [`Call::AskToLeave`] when the viewer stays.
    #[serde(skip)]
    LeaveDeclined,
    /// The answer to [`Call::AskToSignOut`]. None: the viewer stays. Signing out of a server's only account removes the
    /// server too.
    #[serde(skip)]
    SignOutAnswered { removes_server: Option<bool> },
    /// [`Call::SignOut`] is over.
    #[serde(skip)]
    SignedOut,
    /// [`Call::SignOutAccount`] is over.
    #[serde(skip)]
    AccountSignedOut { is_done: bool, was_open: bool },
    /// [`Call::LoadPlay`] found something to play, and the player is ready to open with it.
    #[serde(skip)]
    PlayReady { page: u64 },
    /// The episode that a series' page is to go on with, when the viewer comes back from the player.
    #[serde(skip)]
    Played { series: Option<PlayedSeries> },
    /// The player saved a choice of tracks: which ones it has saved by now.
    #[serde(skip)]
    TracksSaved { tracks: PlayerTrackChoiceReturn },
    /// The player has stopped, and wants to go back.
    PlayerLeft,
    /// The next episode takes the player's place.
    #[serde(skip)]
    NextEpisode,
    /// The debug server opens a title's page.
    #[cfg(any(test, feature = "debug-probes"))]
    #[serde(skip)]
    DebugTitle { id: String },
    /// The debug server opens a player, which is ready.
    #[cfg(any(test, feature = "debug-probes"))]
    DebugPlayer,
    /// The debug server opens the shell anew.
    #[cfg(any(test, feature = "debug-probes"))]
    #[serde(skip)]
    DebugHome,
    /// The debug server opens a page with made-up content.
    #[cfg(any(test, feature = "debug-probes"))]
    #[serde(skip)]
    DebugPreview { preview: Preview },
    /// The debug server wants Change account to hear that another account couldn't be opened.
    #[cfg(any(test, feature = "debug-probes"))]
    #[serde(skip)]
    DebugFailAccountChange,
    /// The debug server leaves all of those.
    #[cfg(any(test, feature = "debug-probes"))]
    #[serde(skip)]
    DebugClosePreviews,
}

/// What the runtime is to do, in this order.
#[derive(Debug, PartialEq)]
pub enum Step {
    /// Show this in the place of what is on screen. It ends a fade that is going on.
    Show {
        screen: Screen,
        /// The viewer comes back to it: focus is to be where it was before it is seen, and its pictures get a moment.
        is_back: bool,
        /// Without a fade.
        is_at_once: bool,
    },
    /// Show this page under the shell's bar, in the place of the one that is there.
    ShowUnderBar {
        page: u64,
    },
    /// Focus comes to the page.
    Enter {
        page: u64,
        entry: RootEntry,
    },
    Tell {
        page: u64,
        told: Told,
    },
    /// Something for the session of which nothing here waits for an answer.
    Call(Call),
    /// Nothing leads back to these pages.
    End(Vec<u64>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Shell { shell: u64, under: Option<u64> },
    Page(u64),
    Player,
}

/// What a page gets from here when it comes on screen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Visit {
    /// False: it belongs to a viewer who has left.
    pub is_current: bool,
    pub is_under_shell: bool,
    pub can_go_back: bool,
    pub played: Option<PlayedSeries>,
    pub saved_tracks: Option<PlayerTrackChoiceReturn>,
}

#[derive(Debug, Default)]
pub struct Navigation {
    journal: Journal,
    /// What Back from Who's watching puts back, after a switch of the profile.
    closed: Option<ClosedProfile>,
    /// The server is being asked about that profile.
    reopening: Option<Reopening>,
    /// The pages that were made and are not over.
    made: Vec<u64>,
    is_screen_fading: bool,
    is_page_fading: bool,
    /// The page that waits until the viewer is signed out, while it is on screen.
    signs_out: Option<u64>,
    /// What the player left for whichever title's page comes next.
    played: Option<PlayedSeries>,
    saved_tracks: Option<PlayerTrackChoiceReturn>,
    steps: Vec<Step>,
}

impl Navigation {
    pub fn step(&mut self, event: Event, host: &mut dyn Host) -> Vec<Step> {
        match event {
            Event::Start => {
                if self.journal.current().is_none() {
                    self.start(host, false);
                }
            }
            Event::Asked { page, request } => self.on_request(host, page, *request),
            Event::Opened { page } => self.gave_return(page),
            Event::Faded { is_under_bar: true } => self.is_page_fading = false,
            Event::Faded { .. } => self.is_screen_fading = false,
            Event::LoginOver => self.on_login_over(host),
            Event::LeftForeground => self.forget_closed_profile_now(host),
            Event::ClosedProfileChecked { is_valid } => self.on_checked(host, is_valid),
            Event::LeaveDeclined => self.stays(),
            Event::SignOutAnswered { removes_server } => self.on_sign_out(host, removes_server),
            Event::SignedOut => self.on_signed_out(host),
            Event::AccountSignedOut { is_done, was_open } => {
                self.on_account_signed_out(host, is_done, was_open);
            }
            Event::PlayReady { page } => self.on_play_ready(host, page),
            Event::Played { series } => self.played = series,
            Event::TracksSaved { tracks } => self.saved_tracks = Some(tracks),
            Event::PlayerLeft => self.on_player_left(),
            Event::NextEpisode => self.on_next_episode(),
            #[cfg(any(test, feature = "debug-probes"))]
            event => self.on_debug(host, event),
        }
        self.finish(host)
    }

    /// Whether a request leads somewhere, and is not for the host.
    pub fn takes(request: &Request) -> bool {
        matches!(
            request,
            Request::Title { .. }
                | Request::SimilarTitle { .. }
                | Request::Episode { .. }
                | Request::Shows { .. }
                | Request::OpenPlayer(_)
                | Request::Person { .. }
                | Request::RequestTitle { .. }
                | Request::Grid { .. }
                | Request::Play { .. }
                | Request::OfferWatchlist
                | Request::OpenProfile { .. }
                | Request::EditProfile { .. }
                | Request::ChoosePicture
                | Request::GoBack
                | Request::SignOut
                | Request::ChangeAccount
                | Request::LeaveProfiles
                | Request::Accounts
                | Request::OpenAccount { .. }
                | Request::AddAccount { .. }
                | Request::SignInAgain { .. }
                | Request::SignOutAccount { .. }
                | Request::RemoveServer { .. }
                | Request::AddServer
                | Request::LeaveApp
                | Request::SwitchProfile
                | Request::HomeSections
                | Request::UseServer { .. }
                | Request::SignedIn { .. }
                | Request::ShowRoot { .. }
                | Request::EnterRoot { .. }
                | Request::OpenOver { .. }
                | Request::ProfileGone { .. }
        )
    }

    fn on_request(&mut self, host: &mut dyn Host, id: u64, request: Request) {
        // What a page asked for before the viewer left it is over.
        if !self.journal.is_on_screen(id) {
            return;
        }
        let Some(page) = self.journal.page(id) else {
            return;
        };
        let is_for_viewer = page.is_for(host.viewer().as_ref());
        match request {
            Request::GoBack => self.leave_page(host, id),
            _ if !is_for_viewer => {}
            Request::Title {
                content_id,
                kind,
                library,
            } => self.open_title(host, id, content_id, kind, library),
            Request::SimilarTitle { content_id, kind } => {
                self.open_similar(host, id, content_id, kind);
            }
            Request::Episode {
                series_id,
                season,
                episode_id,
                library,
            } => self.open_episode(host, id, series_id, season, episode_id, library),
            Request::Shows { content_id } => self.title_shows(id, content_id),
            Request::OpenPlayer(play) => self.open_player(host, id, play),
            Request::Play {
                content_id,
                library,
            } => self.call_later(Call::LoadPlay {
                page: id,
                content_id,
                library,
            }),
            Request::Person { person_id } => {
                self.open(host, Target::Person { id: person_id }, Some(id));
            }
            Request::RequestTitle {
                media_type,
                tmdb_id,
            } => {
                let target = Target::RequestTitle {
                    media_type,
                    tmdb_id,
                };
                self.open(host, target, Some(id));
            }
            Request::Grid { source } => {
                let target = Target::Grid {
                    source,
                    keeps_choices: false,
                };
                self.open(host, target, Some(id));
            }
            Request::HomeSections => self.open(host, Target::HomeSections, Some(id)),
            Request::Accounts if self.signs_out.is_none() => {
                self.open(host, Target::Accounts { is_sample: false }, None);
            }
            Request::ChangeAccount => {
                self.open(host, Target::ChangeAccount { is_sample: false }, None);
            }
            Request::SignOut if self.signs_out.is_none() => self.call_later(Call::AskToSignOut),
            Request::ProfileGone { id } => self.on_profile_gone(host, &id),
            Request::OfferWatchlist
            | Request::ShowRoot { .. }
            | Request::EnterRoot { .. }
            | Request::OpenOver { .. } => self.on_shell_request(host, id, request),
            Request::OpenProfile { .. }
            | Request::EditProfile { .. }
            | Request::ChoosePicture
            | Request::LeaveProfiles
            | Request::SwitchProfile => self.on_profile_request(host, id, request),
            Request::UseServer { .. } | Request::SignedIn { .. } => {
                self.on_sign_in_request(host, id, request);
            }
            request => self.on_account_request(host, id, request),
        }
    }

    /// What a page is to know as it comes on screen.
    pub fn visit(&self, id: u64, viewer: Option<&Viewer>) -> Visit {
        let Some(page) = self.journal.page(id) else {
            return Visit::default();
        };
        let is_in_shell =
            matches!(self.journal.current(), Some(Entry::Shell { shell, .. }) if shell.id != id);
        Visit {
            is_current: page.is_for(viewer),
            is_under_shell: is_in_shell && !page.target.has_own_bar(),
            can_go_back: self.journal.can_go_back(),
            played: page.played.clone(),
            saved_tracks: page.saved_tracks.clone(),
        }
    }

    /// Which page this is.
    pub fn target(&self, id: u64) -> Option<&Target> {
        Some(&self.journal.page(id)?.target)
    }

    /// What is on screen, and what comes on screen while it fades.
    pub fn screen(&self) -> Option<Screen> {
        self.journal.current().map(screen_of)
    }

    /// How many screens Back can go through, the one that is there too.
    #[cfg(any(test, feature = "debug-probes"))]
    pub fn depth(&self) -> usize {
        self.journal.depth()
    }

    /// One page fades into another.
    pub fn is_fading(&self) -> bool {
        self.is_screen_fading || self.is_page_fading
    }

    /// Meanwhile keys go nowhere: one held or let go then was meant for the page before. Only Back reaches a player that
    /// fades in. Its film starts meanwhile, and would come although the viewer has turned away.
    pub fn drops_key(&self, is_back: bool) -> bool {
        self.is_fading() && !(is_back && self.screen() == Some(Screen::Player))
    }

    // ---- From one screen to another

    /// Opens a page over what is on screen.
    fn open(&mut self, host: &mut dyn Host, target: Target, from: Option<u64>) {
        if let Some(page) = self.make(host, target, from) {
            self.arrive(Entry::Page(Box::new(page)));
        }
    }

    /// The same, and no page behind it can be reached any more. False: it couldn't be made.
    fn open_alone(&mut self, host: &mut dyn Host, target: Target) -> bool {
        let Some(page) = self.make(host, target, None) else {
            return false;
        };
        self.arrive(Entry::Page(Box::new(page)));
        self.journal.forget_what_is_behind();
        true
    }

    /// The shell, for the profile that is open now.
    fn open_shell(&mut self, host: &mut dyn Host) {
        host.call(Call::ReadHome);
        let Some(shell) = self.make(host, Target::Shell, None) else {
            return;
        };
        self.arrive(Entry::Shell {
            shell: Box::new(shell),
            under: None,
        });
        self.journal.forget_what_is_behind();
    }

    fn make(&mut self, host: &mut dyn Host, target: Target, from: Option<u64>) -> Option<Page> {
        let viewer = if target.is_nobodys() {
            None
        } else {
            host.viewer()
        };
        let id = host.make(&target, from)?;
        self.made.push(id);
        Some(Page {
            id,
            target,
            viewer,
            shown: None,
            played: None,
            saved_tracks: None,
        })
    }

    fn arrive(&mut self, entry: Entry) {
        self.leave(entry.page());
        let had_screen = self.journal.current().is_some();
        self.journal.push(entry);
        self.show(had_screen, false);
    }

    fn go_back(&mut self) {
        let Some(left) = self.journal.pop() else {
            return;
        };
        let next = self.journal.current().and_then(Entry::page);
        let is_over = is_choice_left_for(left.page(), next);
        self.leave_screen(is_over);
        self.show(true, true);
    }

    /// The viewer leaves what is on screen, for this page or for something else.
    fn leave(&mut self, next: Option<&Page>) {
        let is_over = is_choice_left_for(self.page_on_screen(), next);
        self.leave_screen(is_over);
    }

    fn leave_screen(&mut self, is_choice_over: bool) {
        self.call_later(Call::CloseQuestion);
        self.signs_out = None;
        if is_choice_over {
            self.forget_closed_profile();
        }
    }

    /// Shows what the journal has on top.
    fn show(&mut self, had_screen: bool, is_back: bool) {
        self.take_return();
        let Some(entry) = self.journal.current() else {
            return;
        };
        let screen = screen_of(entry);
        let covers = entry
            .page()
            .is_some_and(|page| page.target.covers_at_once());
        if matches!(entry, Entry::Shell { .. }) {
            self.call_later(Call::ShellComes);
        }
        self.is_page_fading = false;
        self.is_screen_fading = had_screen && !covers;
        self.steps.push(Step::Show {
            screen,
            is_back,
            is_at_once: covers || !had_screen,
        });
    }

    fn call_later(&mut self, call: Call) {
        self.steps.push(Step::Call(call));
    }

    fn tell(&mut self, page: u64, told: Told) {
        self.steps.push(Step::Tell { page, told });
    }

    /// The page on screen, unless it is the shell or the player.
    fn page_on_screen(&self) -> Option<&Page> {
        self.journal.current()?.page()
    }

    fn finish(&mut self, host: &dyn Host) -> Vec<Step> {
        self.forget_profile_of_another_login(host);
        let mut alive: Vec<u64> = self.journal.ids().collect();
        let checked = self.reopening.as_ref().and_then(Reopening::closed);
        for closed in self.closed.iter().chain(checked) {
            alive.extend(closed.ids());
        }
        let made = std::mem::take(&mut self.made).into_iter();
        let (alive, ended): (Vec<_>, Vec<_>) = made.partition(|id| alive.contains(id));
        self.made = alive;
        if !ended.is_empty() {
            self.steps.push(Step::End(ended));
        }
        std::mem::take(&mut self.steps)
    }
}

/// Who's watching was on screen, and there is no way back to it from `next`, as there is from a profile's form and from Change
/// account.
fn is_choice_left_for(left: Option<&Page>, next: Option<&Page>) -> bool {
    let was_choice = left.is_some_and(|page| {
        !page.target.is_sample() && matches!(page.target, Target::Profiles { .. })
    });
    let comes_back = next.is_some_and(|page| {
        matches!(
            page.target,
            Target::ChangeAccount { .. } | Target::ProfileEditor { .. }
        )
    });
    was_choice && !comes_back
}

fn screen_of(entry: &Entry) -> Screen {
    match entry {
        Entry::Shell { shell, under } => Screen::Shell {
            shell: shell.id,
            under: under.as_ref().map(|page| page.id),
        },
        Entry::Page(page) => Screen::Page(page.id),
        Entry::Player => Screen::Player,
    }
}

#[cfg(test)]
mod tests;
