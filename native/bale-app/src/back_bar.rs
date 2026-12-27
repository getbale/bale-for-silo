//! The bar on a page that has none of the shell's (ui-components.md B.4 Back bar, behavior-spec TB-9): the wordmark, and Back
//! where there is somewhere to go back to. The page knows nothing of it: Up from the page's top leads to Back, Down returns to
//! where the page had the focus, and Select does what the Back key does.

use ui::bar_content::Back;
use ui::input::Action;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BackBar {
    drawn: Back,
}

/// What a key does while Back has the focus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Taken {
    /// Nothing, and nobody else gets it: there is nothing beside Back.
    Nothing,
    /// The page has the focus again.
    ToPage,
    GoesBack,
    /// It is the page's, wherever the focus is.
    Pages,
}

impl BackBar {
    /// On a page that covers the shell, or another one of these.
    pub fn over_the_shell() -> Self {
        Self::new(true, false)
    }

    /// On a page that comes before there is a shell, and says what Bale is.
    pub fn of_its_own(has_back: bool) -> Self {
        Self::new(has_back, true)
    }

    fn new(is_shown: bool, has_tagline: bool) -> Self {
        let drawn = Back {
            is_shown,
            has_focus: false,
            has_tagline,
        };
        Self { drawn }
    }

    pub fn drawn(&self) -> Back {
        self.drawn
    }

    pub fn has_focus(&self) -> bool {
        self.drawn.has_focus
    }

    /// A toast stands beside Back, but not on the pages before the shell.
    pub fn has_room(&self) -> bool {
        self.drawn.is_shown && !self.drawn.has_tagline
    }

    /// Back comes or goes. True: it had the focus, which is the page's again.
    pub fn show_back(&mut self, is_shown: bool) -> bool {
        self.drawn.is_shown = is_shown;
        !is_shown && self.leave()
    }

    /// The viewer goes up from the page's top. False: there is no Back to go to.
    pub fn enter(&mut self) -> bool {
        self.drawn.has_focus = self.drawn.is_shown;
        self.drawn.has_focus
    }

    /// The focus goes elsewhere. False: it wasn't here.
    pub fn leave(&mut self) -> bool {
        std::mem::take(&mut self.drawn.has_focus)
    }

    /// A press while Back has the focus, or one that is held.
    pub fn key(&mut self, key: Action, is_repeat: bool) -> Taken {
        match key {
            Action::Down => {
                self.leave();
                Taken::ToPage
            }
            Action::Up | Action::Left | Action::Right => Taken::Nothing,
            Action::Select if is_repeat => Taken::Nothing,
            Action::Select => Taken::GoesBack,
            Action::Back => Taken::Pages,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn up_goes_to_back_and_down_to_the_page_again() {
        let mut bar = BackBar::over_the_shell();
        assert!(!bar.has_focus());
        assert!(bar.enter() && bar.has_focus());
        for key in [Action::Up, Action::Left, Action::Right] {
            assert_eq!(bar.key(key, false), Taken::Nothing);
            assert!(bar.has_focus());
        }
        assert_eq!(bar.key(Action::Down, false), Taken::ToPage);
        assert!(!bar.has_focus());
    }

    #[test]
    fn select_goes_back_once_and_the_back_key_is_the_pages() {
        let mut bar = BackBar::over_the_shell();
        bar.enter();
        assert_eq!(bar.key(Action::Select, true), Taken::Nothing);
        assert_eq!(bar.key(Action::Select, false), Taken::GoesBack);
        assert_eq!(bar.key(Action::Back, false), Taken::Pages);
        // Where the page took it, the viewer is still on Back.
        assert!(bar.has_focus());
    }

    #[test]
    fn without_back_there_is_nothing_above_the_page() {
        let mut bar = BackBar::of_its_own(false);
        assert!(!bar.enter() && !bar.has_focus());
        assert!(!bar.show_back(true));
        assert!(bar.enter());
        // It goes while it has the focus.
        assert!(bar.show_back(false));
        assert!(!bar.has_focus() && !bar.show_back(false));
    }

    #[test]
    fn a_page_before_the_shell_says_what_bale_is_and_has_no_room_for_a_toast() {
        let over = BackBar::over_the_shell();
        assert!(over.drawn().is_shown && !over.drawn().has_tagline && over.has_room());
        let own = BackBar::of_its_own(true);
        assert!(own.drawn().is_shown && own.drawn().has_tagline && !own.has_room());
    }
}
