//! The Detail page's content, platform-neutral: its actions, its sections and their focus stops.

#[cfg(any(windows, test))]
use std::time::{Duration, Instant};

use crate::card::Face;
use crate::card_art::CardArt;
use crate::icon::Icon;
#[cfg(any(windows, test))]
use crate::layout::timing;

/// The host redelivers the hero files whenever a rail's wanted window changes.
/// A failed logo stays settled until the hero changes or the scene is rebuilt.
#[cfg(any(windows, test))]
#[derive(Default)]
pub(crate) enum LogoDecode {
    #[default]
    Idle,
    Pending(u64, String),
    Failed(String),
}

#[cfg(any(windows, test))]
impl LogoDecode {
    pub fn settled_or_pending(&self, key: &str) -> bool {
        matches!(self,Self::Pending(_,k) | Self::Failed(k) if k == key)
    }

    pub fn finish(&mut self, id: u64, current: Option<&str>, success: bool) -> bool {
        if !matches!(self, Self::Pending(request,_) if *request == id) {
            return false;
        }
        let Self::Pending(_, key) = std::mem::take(self) else {
            return false;
        };
        if current != Some(key.as_str()) {
            return false;
        }
        if !success {
            *self = Self::Failed(key);
        }
        true
    }
}

/// The wait for the title's logo (ui-pages.md B.1 "Title slot on Detail"). It belongs to the logo: the page is set
/// several times while its rows arrive.
#[cfg(any(windows, test))]
#[derive(Default)]
pub(crate) struct LogoWait(Option<(String, Instant)>);

#[cfg(any(windows, test))]
impl LogoWait {
    const LENGTH: Duration = Duration::from_millis(timing::LOGO_WAIT);

    /// The page shows its content with `logo` (none: a title without one, or no content). True when that starts a wait.
    pub fn begin(&mut self, logo: Option<&str>, now: Instant) -> bool {
        if self.0.as_ref().map(|(key, _)| key.as_str()) == logo {
            return false;
        }
        self.0 = logo.map(|key| (key.to_owned(), now));
        self.0.is_some()
    }

    /// What is left of the wait.
    pub fn left(&self, now: Instant) -> Duration {
        self.0.as_ref().map_or(Duration::ZERO, |(_, since)| {
            Self::LENGTH.saturating_sub(now.saturating_duration_since(*since))
        })
    }

    /// Whether the slot shows the title as text: there is no logo, it is `lost` (it can't be had or read), or the wait
    /// is over and it still isn't `shown`.
    pub fn wants_text(&self, shown: bool, lost: bool, now: Instant) -> bool {
        !shown && (lost || self.left(now).is_zero())
    }
}

/// What an action does; the host names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionKind {
    Play,
    Restart,
    Trailer,
    /// Watchlist, its state shown by the icon (plus, or check when on the list).
    Watchlist {
        on: bool,
    },
    More,
    /// Request Detail (ui-pages B.2 item 11): Request, white and labelled.
    Request,
    /// Request while it sends: the same white button, "Requesting…"; it takes no input.
    Requesting,
    /// Request after an ended request.
    RequestAgain,
    /// Open in Library: the title's Detail page.
    OpenInLibrary,
    /// A request in progress: the status pill, icon and long label in the rest fill. Information: it takes no focus.
    Status {
        icon: Icon,
    },
    /// Cancel request: rest fill, always labelled.
    Cancel,
    /// Notify me when available / Stop notifying me (`on`): rest fill, always labelled.
    Follow {
        on: bool,
    },
    /// "Audiobooks coming soon" in Play's place (ui-pages B.1, decisions #41): white and labelled, no icon, no
    /// progress tint or time left; it takes focus, and Select does nothing.
    ComingSoon,
}

impl ActionKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Play => "play",
            Self::Restart => "restart",
            Self::Trailer => "trailer",
            Self::Watchlist { .. } => "watchlist",
            Self::More => "more",
            Self::Request => "request",
            Self::Requesting => "requesting",
            Self::RequestAgain => "request-again",
            Self::OpenInLibrary => "open",
            Self::Status { .. } => "status",
            Self::Cancel => "cancel",
            Self::Follow { .. } => "follow",
            Self::ComingSoon => "coming-soon",
        }
    }

    /// The button's icon; none for the coming-soon pill.
    pub fn icon(self) -> Option<Icon> {
        Some(match self {
            Self::Play => Icon::Play,
            Self::Restart | Self::RequestAgain => Icon::RotateCcw,
            Self::Trailer => Icon::SquarePlay,
            Self::Watchlist { on: false } | Self::Request | Self::Requesting => Icon::Plus,
            Self::Watchlist { on: true } => Icon::Check,
            Self::More => Icon::Ellipsis,
            Self::OpenInLibrary => Icon::Film,
            Self::Status { icon } => icon,
            Self::Cancel => Icon::X,
            Self::Follow { on: false } => Icon::Bell,
            Self::Follow { on: true } => Icon::BellOff,
            Self::ComingSoon => return None,
        })
    }

    /// The white, labelled first place (Play, and Request Detail's actions).
    pub fn white(self) -> bool {
        matches!(
            self,
            Self::Play
                | Self::Request
                | Self::Requesting
                | Self::RequestAgain
                | Self::OpenInLibrary
                | Self::ComingSoon
        )
    }

    /// Labelled at rest, not a circle (ui-pages B.2 item 11: Request Detail's actions always read).
    pub fn labelled(self) -> bool {
        self.white()
            || matches!(
                self,
                Self::Status { .. } | Self::Cancel | Self::Follow { .. }
            )
    }

    /// Takes focus (the status pill does not).
    pub fn focusable(self) -> bool {
        !matches!(self, Self::Status { .. })
    }
}

/// How many actions at the row's start take no focus (the status pill): the model's action `i` is the row's `i + lead`.
pub fn lead(actions: &[ActionItem]) -> usize {
    actions.iter().take_while(|a| !a.kind.focusable()).count()
}

/// The kinds of the actions that take focus, in their order.
pub fn focusable_kinds(actions: &[ActionItem]) -> Vec<&'static str> {
    let focusable = &actions[lead(actions)..];
    focusable.iter().map(|action| action.kind.name()).collect()
}

/// One button of the action row (B.1 "Action row").
#[derive(Clone, Debug, PartialEq)]
pub struct ActionItem {
    pub kind: ActionKind,
    /// Play's label (Play, Resume, Play S1:E2), or the label a secondary action shows while it has focus; also its
    /// accessible name.
    pub label: String,
    /// Resume's time left, in secondary ink after the label.
    pub detail: Option<String>,
    /// Resume's watched share (0 to 1): the tint inside the white button.
    pub progress: Option<f32>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SectionShape {
    #[default]
    Poster,
    Wide,
    Cast,
    /// The Details facts (label and value rows): a block, not a rail.
    Facts,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SectionCard {
    pub id: String,
    pub name: String,
    pub face: Face,
    /// An episode without a still has the series' logo over its wide art or poster (ui-components.md "Wide card art").
    pub art: CardArt,
    /// A cast card's role, under the name.
    pub role: String,
    /// An episode's season: its index among the section's tabs.
    pub season: Option<usize>,
    /// The Explore all card that ends the row (a collection's preview): it has no picture and no caption.
    pub explore: bool,
}

/// A season tab (ui-components B.4 Season tabs): its name, the count shown while it has focus ("8 episodes",
/// "3 left") and as Narrator says it ("3 episodes left"), and a started season's watched share (0 when new or
/// finished: no shade).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SeasonTab {
    pub name: String,
    /// The season's number, by which events name the tab; without one, its index.
    pub number: Option<i64>,
    pub count: String,
    pub accessible_count: String,
    pub watched: f32,
}

impl SeasonTab {
    /// Its name for the host: "Season 11, 4 episodes left".
    pub fn accessible_name(&self) -> String {
        format!("{}, {}", self.name, self.accessible_count)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Section {
    /// What the section is ("cast", "related"), when the host says: a late row above it doesn't cost it its place.
    pub kind: Option<String>,
    pub title: String,
    /// The count after the title (B.1 "Row headings on Detail"), when the host shows one.
    pub count: Option<String>,
    pub shape: SectionShape,
    pub cards: Vec<SectionCard>,
    /// [`SectionShape::Facts`]: the rows, label and value.
    pub facts: Vec<(String, String)>,
    /// The episodes: their season tabs, shown in place of the heading (empty for other sections).
    pub tabs: Vec<SeasonTab>,
    /// The selected season's tab, while no episode is focused or remembered.
    pub selected: usize,
    /// The card the rail rests on and focus comes back to (the host's remembered or next-up episode).
    pub remember: Option<usize>,
    /// The visible slot the remembered card is put in, once (a season picked: 0); None keeps the rail's scroll.
    pub remember_slot: Option<usize>,
    /// Skeleton cards before the first card and after the last (PM-Series-6: a neighbouring season still loading);
    /// they take no focus.
    pub skeletons: (usize, usize),
    /// The episodes of a title whose seasons aren't known yet, without tabs, cards or skeleton cards:
    /// [`crate::detail_loading::episodes`] stand in their places, and take no focus.
    pub awaited: bool,
    /// What a season without episodes says where its cards would start (PM-Series-9): a section with tabs and no cards.
    pub empty: Option<String>,
}

/// A late supporting row can move the rows after it. Match each old view at most once,
/// including its in-flight decodes, only when all the content it draws is still the same.
/// The place its rail rests in is not drawn: the view moves there.
pub fn retained_sections(old: &[Section], new: &[Section]) -> Vec<Option<usize>> {
    let mut used = vec![false; new.len()];
    old.iter()
        .map(|section| {
            let at = new
                .iter()
                .enumerate()
                .position(|(i, next)| !used[i] && section.draws_like(next))?;
            used[at] = true;
            Some(at)
        })
        .collect()
}

impl Section {
    /// All but the card its rail rests on and that card's slot are the same.
    fn draws_like(&self, other: &Self) -> bool {
        let Self {
            kind,
            title,
            count,
            shape,
            cards,
            facts,
            tabs,
            selected,
            remember: _,
            remember_slot: _,
            skeletons,
            awaited,
            empty,
        } = self;
        (kind, title, count, shape) == (&other.kind, &other.title, &other.count, &other.shape)
            && (tabs, selected, skeletons, awaited, empty)
                == (
                    &other.tabs,
                    &other.selected,
                    &other.skeletons,
                    &other.awaited,
                    &other.empty,
                )
            && (cards, facts) == (&other.cards, &other.facts)
    }

    /// Its focus stops: the cards, or the facts block as one.
    pub fn stops(&self) -> usize {
        if self.shape == SectionShape::Facts {
            usize::from(!self.facts.is_empty())
        } else {
            self.cards.len()
        }
    }

    /// It is on the page: it has stops, or season tabs (a season still loading), or waits for them.
    pub fn shown(&self) -> bool {
        self.stops() > 0 || !self.tabs.is_empty() || self.awaited
    }

    /// Its heading shows: season tabs, or what waits for them, stand in its place.
    pub fn has_heading(&self) -> bool {
        self.tabs.is_empty() && !self.awaited
    }

    /// Something of it is still loading, with placeholders where it comes.
    pub fn has_placeholders(&self) -> bool {
        self.awaited || self.skeletons != (0, 0)
    }

    /// The cards among `columns` (the realised ones): none for the facts block, whose stop is no card.
    pub fn cards_in(
        &self,
        columns: std::ops::Range<usize>,
    ) -> impl Iterator<Item = (usize, &SectionCard)> {
        columns.filter_map(|c| self.cards.get(c).map(|card| (c, card)))
    }

    /// Stop `stop`'s name for the host: its card's, or the section's heading for the facts block.
    pub fn stop_name(&self, stop: usize) -> &str {
        self.cards.get(stop).map_or(&self.title, |card| &card.name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_logo_settles_once_and_late_completions_cannot_replace_a_new_hero() {
        let mut logo = LogoDecode::Pending(1, "first".into());
        assert!(logo.finish(1, Some("first"), false));
        assert!(matches!(logo, LogoDecode::Failed(_)));
        assert!(logo.settled_or_pending("first"));
        assert!(!logo.settled_or_pending("next"));
        logo = LogoDecode::Pending(2, "next".into());
        assert!(!logo.finish(1, Some("next"), false));
        assert!(logo.finish(2, Some("next"), true));
        assert!(!logo.settled_or_pending("next"));
        logo = LogoDecode::Pending(3, "old".into());
        assert!(!logo.finish(3, Some("new"), false));
        assert!(matches!(logo, LogoDecode::Idle));
    }

    #[test]
    fn a_slow_logo_gives_way_to_the_title_after_the_wait_and_a_quick_one_never_does() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut wait = LogoWait::default();
        // A title without a logo.
        assert!(!wait.begin(None, start));
        assert!(wait.wants_text(false, false, start));
        assert!(wait.begin(Some("logo"), start));
        assert!(!wait.wants_text(false, false, at(699)));
        assert_eq!(wait.left(at(699)), Duration::from_millis(1));
        assert!(wait.wants_text(false, false, at(700)));
        // Decoded in time or late, the logo is what shows; one that can't be had doesn't wait.
        assert!(!wait.wants_text(true, false, at(10)));
        assert!(!wait.wants_text(true, false, at(900)));
        assert!(wait.wants_text(false, true, at(10)));
    }

    #[test]
    fn the_wait_is_the_logos_own() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut wait = LogoWait::default();
        assert!(wait.begin(Some("first"), start));
        // The page set again with its next rows: the same wait goes on.
        assert!(!wait.begin(Some("first"), at(600)));
        assert!(wait.wants_text(false, false, at(700)));
        // Another logo has its own.
        assert!(wait.begin(Some("second"), at(800)));
        assert!(!wait.wants_text(false, false, at(1499)));
        assert!(wait.wants_text(false, false, at(1500)));
        // An error ends it; Retry with the same title waits again.
        assert!(!wait.begin(None, at(1600)));
        assert!(wait.begin(Some("second"), at(2000)));
        assert!(!wait.wants_text(false, false, at(2699)));
    }

    #[test]
    fn late_rows_keep_matching_sections_and_reject_changed_pictures() {
        let cast = Section {
            shape: SectionShape::Cast,
            ..Default::default()
        };
        let mut row = Section {
            cards: vec![SectionCard::default()],
            ..Default::default()
        };
        let old = [cast.clone(), row.clone(), row.clone()];
        let new = [Section::default(), cast, row.clone()];
        assert_eq!(retained_sections(&old, &new), [Some(1), Some(2), None]);
        row.cards[0].art = CardArt::Cover("changed".into());
        assert_eq!(retained_sections(&old, &[row]), [None, None, None]);
    }

    #[test]
    fn a_row_that_differs_in_anything_but_its_place_is_drawn_again() {
        let old = Section {
            cards: vec![SectionCard::default(); 3],
            ..Default::default()
        };
        let kept = |change: fn(&mut Section)| {
            let mut new = old.clone();
            change(&mut new);
            retained_sections(std::slice::from_ref(&old), &[new]) == [Some(0)]
        };
        assert!(kept(|_| {}));
        assert!(kept(|s| s.remember = Some(2)));
        assert!(kept(|s| (s.remember, s.remember_slot) = (Some(2), Some(1))));
        let changes: [fn(&mut Section); 11] = [
            |s| s.kind = Some("cast".into()),
            |s| s.title = "Cast".into(),
            |s| s.count = Some("3".into()),
            |s| s.shape = SectionShape::Cast,
            |s| s.cards[2].id = "id".into(),
            |s| s.facts = vec![("Studio".into(), "Name".into())],
            |s| s.tabs = vec![SeasonTab::default()],
            |s| s.selected = 1,
            |s| s.skeletons = (0, 8),
            |s| s.awaited = true,
            |s| s.empty = Some("No episodes".into()),
        ];
        for (k, change) in changes.into_iter().enumerate() {
            assert!(!kept(change), "change {k}");
        }
    }

    #[test]
    fn the_status_pill_is_not_among_the_buttons_that_take_focus() {
        let action = |kind| ActionItem {
            kind,
            label: String::new(),
            detail: None,
            progress: None,
        };
        let pill = action(ActionKind::Status { icon: Icon::Clock });
        let row = [pill.clone(), action(ActionKind::Follow { on: true })];
        assert_eq!(focusable_kinds(&row), ["follow"]);
        assert!(focusable_kinds(&[pill]).is_empty());
    }

    #[test]
    fn a_season_tab_is_named_with_its_whole_count() {
        let tab = SeasonTab {
            name: "Season 11".into(),
            count: "4 left".into(),
            accessible_count: "4 episodes left".into(),
            ..SeasonTab::default()
        };
        assert_eq!(tab.accessible_name(), "Season 11, 4 episodes left");
    }

    #[test]
    fn a_season_still_loading_keeps_its_tabs_on_the_page() {
        let loading = Section {
            tabs: vec![SeasonTab::default()],
            ..Section::default()
        };
        assert_eq!(loading.stops(), 0);
        assert!(loading.shown() && !loading.has_heading());
        assert!(!Section::default().shown());
    }

    #[test]
    fn episodes_still_to_come_are_on_the_page_without_a_heading_or_a_stop() {
        let awaited = Section {
            title: "Episodes".into(),
            awaited: true,
            ..Section::default()
        };
        assert_eq!(awaited.stops(), 0);
        assert!(awaited.shown() && !awaited.has_heading() && awaited.has_placeholders());
        // A neighbouring season on its way has placeholders too; a row that is all there has none.
        let mut row = Section {
            cards: vec![SectionCard::default()],
            skeletons: (0, 8),
            ..Section::default()
        };
        assert!(row.has_placeholders());
        row.skeletons = (0, 0);
        assert!(!row.has_placeholders());
    }

    #[test]
    fn a_section_with_a_stop_but_no_cards_realises_nothing_and_is_named_by_its_heading() {
        let facts = Section {
            title: "Details".into(),
            shape: SectionShape::Facts,
            facts: vec![("Director".into(), "A".into())],
            ..Section::default()
        };
        assert_eq!(facts.stops(), 1);
        assert_eq!(facts.cards_in(0..8).count(), 0);
        assert_eq!(facts.stop_name(0), "Details");
        let empty = Section {
            facts: Vec::new(),
            ..facts.clone()
        };
        assert_eq!(empty.stops(), 0);
        let rail = Section {
            cards: vec![SectionCard {
                name: "Ann".into(),
                ..SectionCard::default()
            }],
            ..Section::default()
        };
        assert_eq!(rail.cards_in(0..8).map(|(c, _)| c).collect::<Vec<_>>(), [0]);
        assert_eq!(rail.stop_name(0), "Ann");
    }
}
