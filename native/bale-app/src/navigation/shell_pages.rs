//! What the shell asks for: the page under its bar, and the pages over it.

use super::host::Host;
use super::journal::Entry;
use super::target::Target;
use super::{Navigation, Step};
use crate::grid_page::source::Source;
use crate::host::{Request, Told};
use crate::shell::root::{Over, Root};

impl Navigation {
    pub(super) fn on_shell_request(&mut self, host: &mut dyn Host, id: u64, request: Request) {
        let Some(Entry::Shell { shell, under }) = self.journal.current() else {
            return;
        };
        let (shell, under) = (shell.id, under.as_ref().map(|page| page.id));
        if let Request::OfferWatchlist = request {
            if under == Some(id) {
                self.tell(shell, Told::NothingToRecommend);
            }
            return;
        }
        if id != shell {
            return;
        }
        match request {
            Request::ShowRoot { root } => self.show_root(host, root),
            Request::EnterRoot { entry } => {
                if let Some(page) = under {
                    self.steps.push(Step::Enter { page, entry });
                }
            }
            Request::OpenOver { page } => self.open_over(host, page),
            _ => {}
        }
    }

    fn show_root(&mut self, host: &mut dyn Host, root: Root) {
        let Some(page) = self.make(host, Target::of_root(root), None) else {
            return;
        };
        let Some(Entry::Shell { shell, under }) = self.journal.current_mut() else {
            return;
        };
        let (shell, id) = (shell.id, page.id);
        let was_there = under.replace(Box::new(page)).is_some();
        self.is_page_fading = was_there;
        self.steps.push(Step::ShowUnderBar { page: id });
        self.tell(shell, Told::PageShown);
    }

    fn open_over(&mut self, host: &mut dyn Host, page: Over) {
        let target = match page {
            Over::History => Target::Grid {
                source: Source::History {},
                keeps_choices: false,
            },
            Over::Settings => Target::Settings,
            Over::ChangeAccount => Target::ChangeAccount { is_sample: false },
            Over::Profiles { adds } => return self.switch_profile(host, adds),
        };
        self.open(host, target, None);
    }
}
