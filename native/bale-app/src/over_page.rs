//! What stands over a page, whatever the page is: Bale's start screen or an error in its place ([`Cover`]), a line under it
//! with a Retry ([`Request::Warning`](crate::host::Request::Warning)), a line about what went wrong, and what is shown when
//! the page couldn't be drawn at all (behavior-spec ST-6). The page asks for it; where the focus and the keys go meanwhile is
//! decided here.

use ui::input::Action;
use ui::over_page::{Content, Cover as Drawn};

use crate::host::Cover;

/// What a page that couldn't be drawn says.
pub const CANT_OPEN: &str = "This page couldn't open";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct OverPage {
    place: InPlace,
    warning: Option<Warning>,
    notice: Option<String>,
}

/// What stands in the page's place.
#[derive(Clone, Debug, Default, PartialEq)]
enum InPlace {
    #[default]
    Nothing,
    Start,
    /// What the page couldn't get. Its Retry has the focus as long as it is there.
    Error(String),
    /// The page itself couldn't be drawn. The same.
    Failure,
}

#[derive(Clone, Debug, PartialEq)]
struct Warning {
    text: String,
    can_reach: bool,
    has_focus: bool,
}

/// Where the focus goes with a change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    Stays,
    ToRetry,
    ToPage,
}

/// What a key does while Retry has the focus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Taken {
    /// Nothing, and nobody else gets it.
    Nothing,
    /// The page has the focus again.
    ToPage,
    /// What is above the page gets it: its bar, or the shell's.
    Above,
    /// The warning is gone, the page has the focus again, and tries once more.
    RetryRows,
    /// The page tries once more.
    Retry,
    /// The page is to be drawn once more.
    OpenAgain,
    /// It is the page's, wherever the focus is.
    Pages,
}

impl OverPage {
    /// For a page that couldn't be drawn.
    pub fn of_failure() -> Self {
        Self {
            place: InPlace::Failure,
            ..Self::default()
        }
    }

    /// For a page that shows Bale's start screen until it says what it has.
    pub fn of_start() -> Self {
        Self {
            place: InPlace::Start,
            ..Self::default()
        }
    }

    /// Retry in the page's place: the page can't have the focus meanwhile.
    pub fn holds_focus(&self) -> bool {
        matches!(self.place, InPlace::Error(_) | InPlace::Failure)
    }

    /// One of the Retry buttons has it, unless it is on the page's bar.
    pub fn has_focus(&self) -> bool {
        self.holds_focus() || self.warning.as_ref().is_some_and(|line| line.has_focus)
    }

    pub fn set_cover(&mut self, cover: Cover, text: Option<String>) -> Focus {
        self.change(|over| {
            over.place = match cover {
                Cover::None => InPlace::Nothing,
                Cover::Start => InPlace::Start,
                Cover::Error => InPlace::Error(text.unwrap_or_default()),
            };
        })
    }

    pub fn set_warning(&mut self, text: Option<String>, can_reach: bool) -> Focus {
        self.change(|over| {
            let had_focus = over.warning.take().is_some_and(|line| line.has_focus);
            over.warning = text.map(|text| Warning {
                text,
                can_reach,
                has_focus: had_focus,
            });
        })
    }

    pub fn set_notice(&mut self, text: &str) {
        self.notice = Some(text.to_owned());
    }

    fn change(&mut self, change: impl FnOnce(&mut Self)) -> Focus {
        let had_focus = self.has_focus();
        change(self);
        match (had_focus, self.has_focus()) {
            (false, true) => Focus::ToRetry,
            (true, false) => Focus::ToPage,
            _ => Focus::Stays,
        }
    }

    /// A press while the page has the focus. True: it led to the warning's Retry.
    pub fn enter_warning(&mut self, key: Action) -> bool {
        if key != Action::Down || self.has_focus() {
            return false;
        }
        let warning = self.warning.as_mut().filter(|line| line.can_reach);
        warning.map(|line| line.has_focus = true).is_some()
    }

    /// The page takes the focus. False: it was there, or can't leave Retry.
    pub fn leave_warning(&mut self) -> bool {
        let warning = self.warning.as_mut();
        warning.is_some_and(|line| std::mem::take(&mut line.has_focus)) && !self.holds_focus()
    }

    /// A press while Retry has the focus, or one that is held.
    pub fn key(&mut self, key: Action, is_repeat: bool) -> Taken {
        let is_failure = self.place == InPlace::Failure;
        if self.holds_focus() {
            return match key {
                Action::Up if is_failure => Taken::Above,
                // There is nothing around it (StatusViews.kt).
                Action::Up | Action::Down | Action::Left | Action::Right => Taken::Nothing,
                Action::Select if is_repeat => Taken::Nothing,
                Action::Select if is_failure => Taken::OpenAgain,
                Action::Select => Taken::Retry,
                Action::Back => Taken::Pages,
            };
        }
        match key {
            Action::Up | Action::Back => {
                self.leave_warning();
                Taken::ToPage
            }
            Action::Down | Action::Left | Action::Right => Taken::Nothing,
            Action::Select if is_repeat => Taken::Nothing,
            Action::Select => {
                self.warning = None;
                Taken::RetryRows
            }
        }
    }

    /// `mark`: the viewer's accent. `is_seen`: the host's focus is on the page, and not on the page's bar.
    pub fn drawn(&self, mark: u32, is_seen: bool) -> Content {
        let cover = match &self.place {
            InPlace::Nothing => Drawn::None,
            InPlace::Start => Drawn::Start { mark },
            InPlace::Error(text) => Drawn::Error(text.clone()),
            InPlace::Failure => Drawn::Error(CANT_OPEN.to_owned()),
        };
        Content {
            cover,
            warning: self.warning.as_ref().map(|line| line.text.clone()),
            notice: self.notice.clone(),
            retry_has_focus: is_seen && self.has_focus(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIRECTIONS: [Action; 4] = [Action::Up, Action::Down, Action::Left, Action::Right];

    fn with_warning(can_reach: bool) -> OverPage {
        let mut over = OverPage::default();
        let focus = over.set_warning(Some("Some rows couldn't load".to_owned()), can_reach);
        assert_eq!(focus, Focus::Stays);
        over
    }

    #[test]
    fn an_error_has_the_focus_until_the_page_has_something_else() {
        let mut over = OverPage::of_start();
        assert!(!over.has_focus());
        assert_eq!(
            over.set_cover(Cover::Error, Some("No answer".to_owned())),
            Focus::ToRetry
        );
        for key in DIRECTIONS {
            assert_eq!(over.key(key, false), Taken::Nothing);
        }
        assert!(!over.leave_warning() && over.has_focus());
        assert_eq!(over.key(Action::Back, false), Taken::Pages);
        assert_eq!(over.key(Action::Select, true), Taken::Nothing);
        assert_eq!(over.key(Action::Select, false), Taken::Retry);
        // The page reads again, and says so.
        assert!(over.has_focus());
        assert_eq!(over.set_cover(Cover::Start, None), Focus::ToPage);
        assert_eq!(over.set_cover(Cover::None, None), Focus::Stays);
        assert_eq!(over, OverPage::default());
    }

    #[test]
    fn a_failure_leads_up_to_what_is_above_the_page_and_opens_it_again() {
        let mut over = OverPage::of_failure();
        assert!(over.holds_focus());
        assert_eq!(over.key(Action::Up, false), Taken::Above);
        for key in &DIRECTIONS[1..] {
            assert_eq!(over.key(*key, false), Taken::Nothing);
        }
        assert_eq!(over.key(Action::Back, false), Taken::Pages);
        assert_eq!(over.key(Action::Select, true), Taken::Nothing);
        assert_eq!(over.key(Action::Select, false), Taken::OpenAgain);
        let drawn = over.drawn(0, true);
        assert_eq!(drawn.cover, Drawn::Error("This page couldn't open".into()));
        assert!(drawn.retry_has_focus && !over.drawn(0, false).retry_has_focus);
    }

    #[test]
    fn down_leads_to_a_warning_only_where_the_page_says_so() {
        let mut over = with_warning(false);
        assert!(!over.enter_warning(Action::Down) && !over.has_focus());
        // The page comes to its last row.
        over.set_warning(Some("Some rows couldn't load".to_owned()), true);
        for key in [Action::Up, Action::Left, Action::Right, Action::Select] {
            assert!(!over.enter_warning(key));
        }
        assert!(over.enter_warning(Action::Down) && over.has_focus());
        // It is there already.
        assert!(!over.enter_warning(Action::Down));
    }

    #[test]
    fn up_and_back_return_from_a_warning_and_nothing_is_around_it() {
        for key in [Action::Up, Action::Back] {
            let mut over = with_warning(true);
            over.enter_warning(Action::Down);
            for beside in [Action::Down, Action::Left, Action::Right] {
                assert_eq!(over.key(beside, false), Taken::Nothing);
            }
            assert!(over.has_focus());
            assert_eq!(over.key(key, false), Taken::ToPage);
            assert!(!over.has_focus());
        }
    }

    #[test]
    fn a_warnings_retry_hides_it_before_the_page_reads() {
        let mut over = with_warning(true);
        over.enter_warning(Action::Down);
        assert_eq!(over.key(Action::Select, true), Taken::Nothing);
        assert_eq!(over.key(Action::Select, false), Taken::RetryRows);
        assert_eq!(over, OverPage::default());
    }

    #[test]
    fn a_warning_that_goes_gives_the_focus_back() {
        let mut over = with_warning(true);
        over.enter_warning(Action::Down);
        // Another text keeps it.
        assert_eq!(
            over.set_warning(Some("Still".to_owned()), true),
            Focus::Stays
        );
        assert_eq!(over.set_warning(None, false), Focus::ToPage);
        assert!(!over.leave_warning());
    }

    #[test]
    fn a_notice_takes_no_focus() {
        let mut over = OverPage::default();
        over.set_notice("Couldn't do it");
        assert!(!over.has_focus() && !over.enter_warning(Action::Down));
        let drawn = over.drawn(0, true);
        assert_eq!(drawn.notice.as_deref(), Some("Couldn't do it"));
        assert!(!drawn.retry_has_focus);
    }

    #[test]
    fn the_start_screen_has_the_viewers_accent() {
        let drawn = OverPage::of_start().drawn(0xFF12_3456, true);
        assert_eq!(drawn.cover, Drawn::Start { mark: 0xFF12_3456 });
    }

    /// What bale-ui draws has the places of the layout's own table (ui-tokens.md), which bale-ui can't read.
    #[test]
    fn its_places_are_the_layouts() {
        use bale_core::layout_tokens::{LayoutPlatform, compute};
        use ui::layout::{Layout, XBOX};
        use ui::over_page::{notice, start_bar};

        let table = compute(LayoutPlatform::XBOX).unwrap();
        let layout = Layout::new(XBOX);
        let [left, top, width, height] = start_bar(&layout, (960.0, 540.0)).map(f64::from);
        assert_eq!(width, table.app_start_bar_width);
        assert_eq!(height, table.app_start_bar_height);
        assert_eq!(left, (960.0 - width) / 2.0);
        assert_eq!(top, 270.0 + table.app_start_bar_offset);

        let [left, top, width, height] = notice(&layout).map(f64::from);
        let accounts_left = table.content_left + table.settings_category_width + table.gap_large;
        let accounts_top = table.search_header_top + table.page_title.line_height + table.gap_large;
        assert_eq!(left, accounts_left);
        assert_eq!(top, accounts_top - table.gap_large);
        assert_eq!(width, table.content_right - accounts_left);
        assert_eq!(height, table.caption.line_height);
    }
}
