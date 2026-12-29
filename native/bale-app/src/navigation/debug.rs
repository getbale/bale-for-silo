//! Where the debug server goes by itself.

use super::host::Host;
use super::journal::Entry;
use super::target::{Target, Title};
use super::{Event, Navigation, Screen};
use crate::host::Told;
use crate::search_page;
use crate::sign_in_page::{Opens, Sample};

/// The profile that the made-up form is about.
const FIXTURE: &str = "fixture-viewer";

/// A page with made-up content. Nothing on it is sent or kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preview {
    Profiles { opens_pad: bool },
    NewProfile,
    EditProfile,
    ProfilePicture,
    Accounts,
    ChangeAccount,
    SignIn { sample: Sample },
    Requests,
    Search(search_page::Sample),
}

impl Navigation {
    pub(super) fn on_debug(&mut self, host: &mut dyn Host, event: Event) {
        match event {
            Event::DebugTitle { id } => {
                let title = Title {
                    id,
                    ..Title::default()
                };
                let was_player = self.screen() == Some(Screen::Player);
                self.open(host, Target::Title(title), None);
                if was_player {
                    self.journal.forget_the_one_below();
                }
            }
            Event::DebugPlayer if self.screen() == Some(Screen::Player) => self.on_next_episode(),
            Event::DebugPlayer => self.arrive(Entry::Player),
            Event::DebugHome => self.open_shell(host),
            Event::DebugPreview { preview } => {
                self.close_previews(host, true);
                self.open_preview(host, preview);
            }
            Event::DebugFailAccountChange => {
                let page = self.page_on_screen();
                let asked = page.and_then(|page| match page.target {
                    Target::ChangeAccount { is_sample } => Some((page.id, is_sample)),
                    _ => None,
                });
                if let Some((page, is_sample)) = asked {
                    self.accounts_changed(page, false, is_sample);
                }
            }
            Event::DebugClosePreviews => _ = self.close_previews(host, true),
            _ => {}
        }
    }

    /// Made-up profiles stay under both forms: Save and Back can't enter the real household.
    fn open_preview(&mut self, host: &mut dyn Host, preview: Preview) {
        let profiles = |opens_pad| Target::Profiles {
            adds: false,
            opened: None,
            is_sample: true,
            opens_pad,
        };
        let editor = |profile: Option<&str>| Target::ProfileEditor {
            profile: profile.map(str::to_owned),
            is_sample: true,
        };
        let pages = match preview {
            Preview::Profiles { opens_pad } => vec![profiles(opens_pad)],
            Preview::NewProfile => vec![profiles(false), editor(None)],
            Preview::EditProfile => vec![profiles(false), editor(Some(FIXTURE))],
            Preview::ProfilePicture => {
                let picture = Target::ProfilePicture {
                    profile: Some(FIXTURE.to_owned()),
                    is_sample: true,
                };
                vec![profiles(false), editor(Some(FIXTURE)), picture]
            }
            Preview::Accounts => vec![Target::Accounts { is_sample: true }],
            Preview::ChangeAccount => vec![Target::ChangeAccount { is_sample: true }],
            Preview::SignIn { sample } => vec![Target::SignIn {
                opens: Opens::Address,
                chooses: false,
                sample: Some(sample),
            }],
            Preview::Requests => return self.tell_shell(Told::ShowRequestsSample),
            Preview::Search(sample) => return self.tell_shell(Told::ShowSearchSample(sample)),
        };
        let mut from = None;
        for page in pages {
            self.open(host, page, from);
            from = self.page_on_screen().map(|page| page.id);
        }
    }

    fn tell_shell(&mut self, told: Told) {
        if let Some(Screen::Shell { shell, .. }) = self.screen() {
            self.tell(shell, told);
        }
    }
}
