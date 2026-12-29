//! What the shell reads: the libraries and which of them have collections, the account's profiles, and whether the viewer
//! may request titles. It also reads what the cards of every page follow: the badges, and whose ratings the server shows.

use std::collections::{HashSet, VecDeque};

use bale_core::api::ApiError;
use bale_core::household::Members;

use super::calls::{Answer, Call, Chosen, REQUESTS};
use super::profile_menu::Others;
use super::root::Root;
use super::tabs::{LibraryTab, Tab};
use super::{Request, Shell, Step};

/// The libraries are asked about one after another, and count together at the end (TvMainShell.kt librariesWithCollections).
#[derive(Debug)]
pub(super) struct Probe {
    left: VecDeque<String>,
    with_collections: HashSet<String>,
}

impl Shell {
    pub(super) fn on_answer(&mut self, call: Call, answer: Result<Answer, ApiError>) {
        match (call, answer) {
            (Call::Libraries { .. }, Ok(Answer::Libraries { tabs, chosen })) => {
                self.on_libraries(tabs, chosen);
            }
            // Home and the fixed tabs work without them.
            (Call::Libraries { .. }, _) => self.on_libraries(Vec::new(), Chosen::new()),
            (Call::HasCollections { library }, answer) => {
                self.on_probed(&library, matches!(answer, Ok(Answer::HasCollections(true))));
            }
            (Call::Profiles, Ok(Answer::Profiles(members))) => self.on_profiles(&members),
            (Call::Requests { .. }, Ok(Answer::Requests(status))) => {
                self.on_requests(status.is_enabled());
                self.ask(Request::RequestsRead);
            }
            // Also without an answer: then the cards get Bale's own badges.
            (Call::Badges { .. } | Call::Ratings, _) => self.ask(Request::LookRead),
            // What was known before still counts.
            _ => {}
        }
    }

    // ---- The libraries

    fn on_libraries(&mut self, tabs: Vec<LibraryTab>, chosen: Chosen) {
        self.libraries = Some(tabs);
        self.chosen = chosen;
        self.show_tabs();
        self.select(Tab::Home);
        self.with_collections = None;
        if self.is_on_screen {
            self.probe_collections();
        }
    }

    /// Also those of a tab that isn't shown: it can be turned on in Settings.
    pub(super) fn probe_collections(&mut self) {
        let mut left = VecDeque::new();
        for tab in self.libraries.iter().flatten() {
            for library in &tab.libraries {
                if !left.contains(&library.id) {
                    left.push_back(library.id.clone());
                }
            }
        }
        self.probe = (!left.is_empty()).then(|| Probe {
            left,
            with_collections: HashSet::new(),
        });
        self.probe_next();
    }

    fn probe_next(&mut self) {
        let next = self.probe.as_ref().and_then(|probe| probe.left.front());
        if let Some(library) = next.cloned() {
            self.call(Call::HasCollections { library });
        }
    }

    /// A library that can't be asked counts as one without collections, and the others are asked all the same.
    fn on_probed(&mut self, library: &str, has_collections: bool) {
        let Some(probe) = &mut self.probe else {
            return;
        };
        if probe.left.front().is_none_or(|asked| asked != library) {
            return;
        }
        probe.left.pop_front();
        if has_collections {
            probe.with_collections.insert(library.to_owned());
        }
        if !probe.left.is_empty() {
            self.probe_next();
        } else if let Some(probe) = self.probe.take() {
            self.with_collections = Some(probe.with_collections);
        }
    }

    // ---- The profile menu

    /// Whether the menu has Requests; and the badges, which are as old.
    pub(super) fn read_requests(&mut self) {
        let has_profile = self.open_profile().is_some();
        self.call(Call::Badges { has_profile });
        self.steps.push(Step::End(REQUESTS));
        let viewer = self.viewer;
        self.call(Call::Requests { viewer });
    }

    fn on_requests(&mut self, enabled: bool) {
        self.requests = enabled;
        self.sync_rows();
        // The server doesn't take them any more, and the viewer looks at them.
        if !enabled && self.root == Some(Root::Requests) && !self.tabs.is_empty() {
            self.select(Tab::Home);
            self.enter_selected(false);
        }
    }

    fn open_profile(&self) -> Option<&str> {
        self.start.profile.as_deref().filter(|id| !id.is_empty())
    }

    fn on_profiles(&mut self, members: &Members) {
        let open = self.open_profile();
        // The list names no profile, so a deleted one is missing in it (AuthService.swift reconcileAvailableProfiles).
        if let Some(id) = open.filter(|id| members.by_id(id).is_none()) {
            let id = id.to_owned();
            self.ask_or_owe(Request::ProfileGone { id });
            return;
        }
        self.others = Others::of(members);
        self.sync_rows();
        let count = members.all.len();
        self.ask_or_owe(Request::ProfileCount { count });
    }
}
