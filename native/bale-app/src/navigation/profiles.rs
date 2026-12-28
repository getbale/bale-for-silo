//! Who's watching: another profile, and the way back to the one that a switch has closed (AppRouter.swift switchProfile).

use super::host::{Call, Host, Viewer};
use super::journal::{self, Entry};
use super::target::Target;
use super::{Navigation, Step};
use crate::host::{Request, Told};

/// What a switch of the profile has closed.
#[derive(Debug)]
pub struct ClosedProfile {
    /// The login it is on.
    session: u64,
    entries: Vec<Entry>,
}

impl ClosedProfile {
    pub fn ids(&self) -> impl Iterator<Item = u64> {
        journal::ids(&self.entries)
    }
}

/// The server is asked whether the closed profile may be opened again.
#[derive(Debug)]
pub struct Reopening {
    /// None: the viewer has gone somewhere else meanwhile.
    closed: Option<ClosedProfile>,
}

impl Reopening {
    pub fn closed(&self) -> Option<&ClosedProfile> {
        self.closed.as_ref()
    }
}

impl Navigation {
    pub(super) fn on_profile_request(&mut self, host: &mut dyn Host, id: u64, request: Request) {
        let is_sample = self.target(id).is_some_and(Target::is_sample_household);
        match request {
            Request::EditProfile { profile } => {
                self.open(host, Target::ProfileEditor { profile, is_sample }, Some(id));
            }
            Request::ChoosePicture => {
                let profile = None;
                self.open(
                    host,
                    Target::ProfilePicture { profile, is_sample },
                    Some(id),
                );
            }
            Request::LeaveProfiles => self.leave_profiles(host, id),
            Request::OpenProfile { profile, proof } if !is_sample => {
                if host.call(Call::OpenProfile { profile, proof }).is_done {
                    self.forget_closed_profile_now(host);
                    self.open_shell(host);
                }
            }
            Request::SwitchProfile => self.switch_profile(host, false),
            _ => {}
        }
    }

    /// Closes the profile for a while, and asks who is watching. `adds`: with the form for a new profile.
    pub(super) fn switch_profile(&mut self, host: &mut dyn Host, adds: bool) {
        self.forget_closed_profile_now(host);
        let session = host.viewer().map(|viewer| viewer.session);
        let opened = host.call(Call::CloseProfile).profile;
        let Some(session) = session else {
            return;
        };
        self.ask_who_is_watching(host, adds, opened, session);
    }

    fn ask_who_is_watching(
        &mut self,
        host: &mut dyn Host,
        adds: bool,
        opened: Option<String>,
        session: u64,
    ) {
        let was_open = opened.is_some();
        let target = Target::who_is_watching(adds, opened);
        let Some(page) = self.make(host, target, None) else {
            return;
        };
        self.arrive(Entry::Page(Box::new(page)));
        // Who's watching has nothing behind it. Only a switch that is called off puts the pages back, once the same viewer
        // is open again.
        let mut entries = self.journal.take();
        self.journal.put_back(entries.split_off(entries.len() - 1));
        if was_open && !entries.is_empty() {
            self.closed = Some(ClosedProfile { session, entries });
        }
    }

    /// Back from Who's watching: to the profile that a switch has closed (ProfileSelectionView.swift), else out of Bale, if
    /// the viewer wants that.
    pub(super) fn leave_profiles(&mut self, host: &mut dyn Host, id: u64) {
        if self.target(id).is_some_and(Target::is_sample) {
            if !self.close_previews(host, false) {
                self.tell(id, Told::Stays);
            }
            return;
        }
        if self.reopening.is_some() {
            return;
        }
        let now = host.viewer().map(|viewer| viewer.session);
        if now.is_some()
            && let Some(closed) = self.closed.take()
        {
            self.reopening = Some(Reopening {
                closed: Some(closed),
            });
            self.call_later(Call::CheckClosedProfile);
            return;
        }
        self.call_later(Call::AskToLeave);
        self.tell(id, Told::Stays);
    }

    /// The server has said whether the closed profile may be opened again.
    pub(super) fn on_checked(&mut self, host: &mut dyn Host, is_valid: bool) {
        let Some(Reopening { closed }) = self.reopening.take() else {
            return;
        };
        let chooses = self
            .journal
            .current()
            .is_some_and(Entry::is_who_is_watching);
        let session = host.viewer().map(|viewer| viewer.session);
        if let Some(closed) = closed
            && is_valid
            && chooses
            && session == Some(closed.session)
            && host.call(Call::ReopenProfile).is_done
        {
            let mut entries = closed.entries;
            entries.extend(self.journal.take());
            self.journal.put_back(entries);
            self.go_back();
            return;
        }
        // AppRouter.swift cancelProfileSwitch: the picker stays, and the next Back leaves it.
        if chooses && let Some(page) = self.page_on_screen() {
            let id = page.id;
            self.tell(id, Told::Stays);
        }
    }

    /// Apple b5c73e3a (ContentView.swift siloProfileSelectionRequired): the open profile was deleted, so Who's watching takes
    /// the place of everything. It stays up even with one profile left. A late answer about a profile that isn't open any
    /// more changes nothing.
    pub(super) fn on_profile_gone(&mut self, host: &mut dyn Host, id: &str) {
        let Some(Viewer { session, profile }) = host.viewer() else {
            return;
        };
        if profile.as_deref() != Some(id) {
            return;
        }
        self.forget_closed_profile_now(host);
        host.call(Call::LeaveProfile);
        self.ask_who_is_watching(host, false, None, session);
    }

    /// There is no way back to the profile that a switch has closed.
    pub(super) fn forget_closed_profile(&mut self) {
        if self.drop_closed_profile() {
            self.steps.push(Step::Call(Call::ForgetClosedProfile));
        }
    }

    /// The same, before the session changes in this step.
    pub(super) fn forget_closed_profile_now(&mut self, host: &mut dyn Host) {
        if self.drop_closed_profile() {
            host.call(Call::ForgetClosedProfile);
        }
    }

    /// The way back ends with the login that the closed profile is on, however that ended.
    pub(super) fn forget_profile_of_another_login(&mut self, host: &dyn Host) {
        let checked = self.reopening.as_ref().and_then(Reopening::closed);
        let Some(closed) = self.closed.as_ref().or(checked) else {
            return;
        };
        if host.viewer().map(|viewer| viewer.session) != Some(closed.session) {
            self.forget_closed_profile();
        }
    }

    fn drop_closed_profile(&mut self) -> bool {
        let was_closed = self.closed.take().is_some();
        let was_checked = self.reopening.as_mut().and_then(|it| it.closed.take());
        was_closed || was_checked.is_some()
    }
}
