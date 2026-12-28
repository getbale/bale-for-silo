//! Who has the focus. One element of the host's has it for everything that Rust draws, and stands for one of three: the page,
//! the shell's bar, or what is open over both.

use super::host::Holder;

/// What follows from a change: the first loses the focus before the second gets it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Moved {
    pub from: Option<Holder>,
    pub to: Option<Holder>,
}

#[derive(Debug, Default)]
pub struct Focus {
    /// The host's element has the window's focus.
    has_element: bool,
    /// Who has it when nothing is open over the pages. None: there is only the player, or nothing yet.
    under_layer: Option<Holder>,
    /// Something is open over the pages.
    is_layer_open: bool,
    /// The page draws over the shell, and has every key meanwhile.
    is_over_shell: bool,
    /// Who was told last that the focus is there.
    told: Option<Holder>,
}

impl Focus {
    /// Who the element stands for, whether or not it has the focus.
    pub fn holder(&self) -> Option<Holder> {
        if self.is_layer_open {
            Some(Holder::Layer)
        } else {
            self.under_layer
        }
    }

    /// The one with the focus.
    pub fn owner(&self) -> Option<Holder> {
        self.holder().filter(|_| self.has_element)
    }

    /// The host's element has the window's focus.
    pub fn has_element(&self) -> bool {
        self.has_element
    }

    pub fn is_layer_open(&self) -> bool {
        self.is_layer_open
    }

    /// Who is to hear of a change now. Whoever asks passes it on.
    pub fn settle(&mut self) -> Moved {
        let owner = self.owner();
        if owner == self.told {
            return Moved::default();
        }
        Moved {
            from: std::mem::replace(&mut self.told, owner),
            to: owner,
        }
    }

    /// The window's focus came to the element or left it.
    pub fn element_changed(&mut self, has_focus: bool) {
        self.has_element = has_focus;
    }

    /// What is on screen is about to go: nobody of it has the focus any more.
    pub fn screen_leaves(&mut self) {
        self.under_layer = None;
        self.is_over_shell = false;
    }

    /// Something else is on screen, and this has the focus of it. None: the player has its own.
    pub fn screen_comes(&mut self, holder: Option<Holder>) {
        self.under_layer = holder;
        self.is_over_shell = false;
    }

    /// The page or the bar takes the focus. False: something else has it and keeps it.
    pub fn take(&mut self, holder: Holder) -> bool {
        let is_kept = self.is_layer_open || (self.is_over_shell && holder == Holder::Bar);
        // Nobody has it under the layer when the page there has only just come.
        if !is_kept || self.under_layer.is_none() {
            self.under_layer = Some(holder);
        }
        !is_kept
    }

    /// The page under the bar goes, and another one takes its place.
    pub fn page_goes(&mut self) {
        if self.under_layer == Some(Holder::Page) {
            self.under_layer = None;
        }
        self.is_over_shell = false;
    }

    /// A page has just been drawn, also in the place of one that couldn't be: it has heard nothing so far.
    pub fn page_opened(&mut self) {
        if self.told == Some(Holder::Page) {
            self.told = None;
        }
    }

    pub fn open_layer(&mut self) {
        self.is_layer_open = true;
    }

    /// Whoever had the focus before has it again. False: nothing was open.
    pub fn close_layer(&mut self) -> bool {
        std::mem::take(&mut self.is_layer_open)
    }

    pub fn is_over_shell(&self) -> bool {
        self.is_over_shell
    }

    /// The page draws over the shell from now on, or doesn't any more. It had the focus as it began, and keeps it.
    pub fn set_over_shell(&mut self, is_over_shell: bool) {
        self.is_over_shell = is_over_shell;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn moved(from: Option<Holder>, to: Option<Holder>) -> Moved {
        Moved { from, to }
    }

    /// A page under the shell's bar, with the window's focus.
    fn on_page() -> Focus {
        let mut focus = Focus::default();
        focus.element_changed(true);
        focus.screen_comes(Some(Holder::Page));
        assert_eq!(focus.settle(), moved(None, Some(Holder::Page)));
        focus
    }

    #[test]
    fn the_focus_goes_up_to_the_bar_and_down_again() {
        let mut focus = on_page();
        assert!(focus.take(Holder::Bar));
        assert_eq!(focus.settle(), moved(Some(Holder::Page), Some(Holder::Bar)));
        assert_eq!(focus.settle(), Moved::default(), "each hears it once");
        assert!(focus.take(Holder::Page));
        assert_eq!(focus.settle(), moved(Some(Holder::Bar), Some(Holder::Page)));
    }

    #[test]
    fn a_page_that_goes_takes_only_its_own_focus_with_it() {
        let mut focus = on_page();
        focus.page_goes();
        assert_eq!(focus.settle(), moved(Some(Holder::Page), None));
        assert!(focus.take(Holder::Bar));
        focus.settle();
        focus.page_goes();
        assert_eq!(focus.settle(), Moved::default(), "the bar keeps it");
    }

    #[test]
    fn a_page_that_opens_again_hears_that_it_has_the_focus() {
        let mut focus = on_page();
        focus.page_opened();
        assert!(focus.take(Holder::Page));
        assert_eq!(focus.settle(), moved(None, Some(Holder::Page)));
        // Beside the bar, which has it, nothing changes.
        focus.take(Holder::Bar);
        focus.settle();
        focus.page_opened();
        assert_eq!(focus.settle(), Moved::default());
    }

    #[test]
    fn a_page_that_comes_under_the_layer_has_the_focus_after_it() {
        let mut focus = on_page();
        focus.open_layer();
        focus.page_goes();
        assert!(!focus.take(Holder::Page));
        assert_eq!(focus.holder(), Some(Holder::Layer));
        focus.close_layer();
        assert_eq!(focus.holder(), Some(Holder::Page));
    }

    #[test]
    fn nobody_has_it_while_the_window_has_it_elsewhere() {
        let mut focus = on_page();
        focus.element_changed(false);
        assert_eq!(focus.settle(), moved(Some(Holder::Page), None));
        assert!(focus.take(Holder::Bar));
        assert_eq!(focus.settle(), Moved::default());
        focus.element_changed(true);
        assert_eq!(focus.settle(), moved(None, Some(Holder::Bar)));
    }

    #[test]
    fn what_is_open_over_the_pages_keeps_it() {
        let mut focus = on_page();
        focus.open_layer();
        assert_eq!(
            focus.settle(),
            moved(Some(Holder::Page), Some(Holder::Layer))
        );
        assert!(!focus.take(Holder::Page) && !focus.take(Holder::Bar));
        assert_eq!(focus.settle(), Moved::default());
        assert!(focus.close_layer());
        assert_eq!(
            focus.settle(),
            moved(Some(Holder::Layer), Some(Holder::Page))
        );
        assert!(!focus.close_layer());
    }

    #[test]
    fn it_goes_back_to_the_bar_when_that_had_it() {
        let mut focus = on_page();
        focus.take(Holder::Bar);
        focus.open_layer();
        focus.close_layer();
        assert_eq!(focus.settle().to, Some(Holder::Bar));
    }

    #[test]
    fn a_page_that_draws_over_the_shell_keeps_it() {
        let mut focus = on_page();
        focus.set_over_shell(true);
        assert!(!focus.take(Holder::Bar));
        assert_eq!(focus.owner(), Some(Holder::Page));
        focus.set_over_shell(false);
        assert!(focus.take(Holder::Bar));
    }

    #[test]
    fn another_screen_starts_anew() {
        let mut focus = on_page();
        focus.set_over_shell(true);
        focus.screen_leaves();
        assert_eq!(focus.settle(), moved(Some(Holder::Page), None));
        focus.screen_comes(Some(Holder::Bar));
        assert_eq!(focus.settle(), moved(None, Some(Holder::Bar)));
        focus.screen_leaves();
        focus.screen_comes(None);
        assert_eq!(focus.settle(), moved(Some(Holder::Bar), None));
        assert_eq!(focus.holder(), None, "the player has its own");
    }

    #[test]
    fn a_question_that_outlives_its_page_gives_the_focus_to_the_next() {
        let mut focus = on_page();
        focus.open_layer();
        focus.settle();
        focus.screen_leaves();
        focus.screen_comes(Some(Holder::Bar));
        assert_eq!(focus.settle(), Moved::default());
        focus.close_layer();
        assert_eq!(
            focus.settle(),
            moved(Some(Holder::Layer), Some(Holder::Bar))
        );
    }
}
