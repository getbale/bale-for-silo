//! What the page of a requested title looks like, and where focus goes on it.

use bale_core::api::ApiError;
use bale_core::request_calls::{Doing, RequestCard, RequestedTitle, Shown};
use bale_core::request_detail::{Action, ActionKind, StatusIcon};
use ui::detail_content::{self, State};
use ui::detail_page::{self, ActionItem, Section, SectionShape};
use ui::detail_place::FocusPlace;
use ui::icon::Icon;

use super::{Place, RequestTitlePage};
use crate::detail_cards::{Draw, section_card};
use crate::host::{Request, ToastKind};
use crate::landing_cards::drawn_hero;
use crate::request_texts;

/// The day of the viewer's request, which only the host can write.
#[derive(Default)]
pub struct Day {
    /// What the host was asked, until it answers.
    asked: Option<String>,
    /// A moment, and its day; None: it has none.
    known: Option<(String, Option<String>)>,
}

/// For the debug server.
pub enum Focused {
    Nothing,
    /// The back bar.
    Above,
    Card(usize),
    Action(usize, &'static str),
    Synopsis,
    Retry,
}

impl RequestTitlePage {
    /// The title as it stands now. It waits for the day of the viewer's request.
    pub(super) fn show(&mut self) {
        let Some(title) = &self.title else {
            return;
        };
        let time = title.requested_at();
        let is_known = |time: &String| matches!(&self.day.known, Some((of, _)) if of == time);
        if let Some(time) = time.as_ref().filter(|time| !is_known(time)) {
            if self.day.asked.as_ref() != Some(time) {
                self.day.asked = Some(time.clone());
                self.ask(Request::Day { time: time.clone() });
            }
            return;
        }
        let known = self.day.known.as_ref().filter(|_| time.is_some());
        let shown = title.shown(Doing {
            day: known.and_then(|(_, day)| day.as_deref()),
            submitting: self.changes.submitting.is_some(),
            cancelling: self.changes.cancelling.is_some(),
        });
        let page = Box::new(drawn_page(title, &shown, &self.alert));
        let name = title.title().to_owned();
        let cards = title.recommendations();
        let is_first = std::mem::take(&mut self.returns);
        let focus = is_first
            .then(|| self.place.on(&page.actions, cards))
            .flatten();
        self.drawn = shown;
        self.draw(Draw::Page { page, focus });
        if is_first {
            self.ask(Request::Page { title: name });
        }
        // Each stop's name is told when focus comes to it.
        self.ask(Request::Names {
            names: Vec::new(),
            append: false,
            total: None,
        });
    }

    pub(super) fn on_day(&mut self, time: String, day: Option<String>) {
        if self.day.asked.take_if(|asked| *asked == time).is_some() {
            self.day.known = Some((time, day));
            self.show();
        }
    }

    /// A title that is there stays: no action of the viewer's failed, so a toast says it (ui-components B.3 item 6).
    pub(super) fn show_failure(&mut self, error: &ApiError) {
        let text = request_texts::failure(error, request_texts::NO_LIST);
        if self.title.is_some() {
            let kind = ToastKind::Info;
            self.ask(Request::Toast { text, kind });
        } else {
            self.has_failed = true;
            self.draw(Draw::State(State::Error {
                message: text,
                button: "Retry".to_owned(),
            }));
        }
    }

    pub(super) fn description(&self) -> String {
        let button = |index: usize| {
            let action = self.drawn.actions.get(index);
            action.map_or("none".to_owned(), described)
        };
        // The first drawing of a visit is the one that puts focus back.
        let is_drawn = !self.returns;
        let state = match (is_drawn, self.has_failed) {
            (true, _) => "content",
            (_, true) => "error",
            _ => "loading",
        };
        let alert = match self.alert.as_str() {
            "" => "none".to_owned(),
            alert => format!("\"{alert}\""),
        };
        let cards = self.title.as_ref().filter(|_| is_drawn);
        format!(
            "Request detail: state={state} primary={} second={} focus={} submitting={} cancelling={} following={} rail={} alert={alert}",
            button(0),
            button(1),
            self.focused.name(),
            self.changes.submitting.is_some(),
            self.changes.cancelling.is_some(),
            self.changes.following.is_some(),
            cards.map_or(0, |title| title.recommendations().len()),
        )
    }
}

impl Place {
    /// Where it is on the page now; None: it isn't there, and focus starts where a new page's does.
    fn on(&self, actions: &[ActionItem], cards: &[RequestCard]) -> Option<FocusPlace> {
        if let Self::Card(key) = self {
            let column = cards.iter().position(|card| card.key == *key)?;
            return Some(FocusPlace::Card { section: 0, column });
        }
        if *self == Self::Synopsis {
            return Some(FocusPlace::Synopsis);
        }
        let is_it = |action: &ActionItem| {
            action.kind.focusable() && Self::of_action(action.kind.name()) == *self
        };
        actions.iter().position(is_it).map(FocusPlace::Action)
    }
}

impl Focused {
    fn name(&self) -> String {
        match self {
            Self::Nothing => "none".to_owned(),
            Self::Above => "backbar".to_owned(),
            Self::Card(column) => format!("card {column}"),
            Self::Action(index, kind) => format!("action {index} {kind}"),
            Self::Synopsis => "synopsis".to_owned(),
            Self::Retry => "retry".to_owned(),
        }
    }
}

fn drawn_page(title: &RequestedTitle, shown: &Shown, alert: &str) -> detail_content::Page {
    detail_content::Page {
        hero: drawn_hero(title.hero(shown, alert)),
        actions: shown.actions.iter().map(button).collect(),
        sections: more_like_it(title.recommendations()).into_iter().collect(),
        badges: None,
    }
}

/// None without any: no heading stands alone. It has no kind: the drawn page keeps focus on the place in the row, not on
/// the card.
fn more_like_it(cards: &[RequestCard]) -> Option<Section> {
    let cards = cards.iter().map(|card| section_card(card.face()));
    let cards: Vec<_> = cards.collect();
    (!cards.is_empty()).then(|| Section {
        title: "More like this".to_owned(),
        shape: SectionShape::Poster,
        cards,
        ..Section::default()
    })
}

fn button(action: &Action) -> ActionItem {
    ActionItem {
        kind: match action.kind {
            ActionKind::Request => detail_page::ActionKind::Request,
            ActionKind::Requesting => detail_page::ActionKind::Requesting,
            ActionKind::RequestAgain => detail_page::ActionKind::RequestAgain,
            ActionKind::OpenInLibrary => detail_page::ActionKind::OpenInLibrary,
            ActionKind::Status(icon) => detail_page::ActionKind::Status {
                icon: match icon {
                    StatusIcon::Clock => Icon::Clock,
                    StatusIcon::Download => Icon::Download,
                    StatusIcon::Info => Icon::Info,
                },
            },
            ActionKind::Cancel => detail_page::ActionKind::Cancel,
            ActionKind::Follow { on } => detail_page::ActionKind::Follow { on },
        },
        label: action.label.clone(),
        detail: None,
        progress: None,
    }
}

fn described(action: &Action) -> String {
    let icon = match action.kind {
        ActionKind::Status(StatusIcon::Clock) => " clock",
        ActionKind::Status(StatusIcon::Download) => " download",
        ActionKind::Status(StatusIcon::Info) => " info",
        _ => "",
    };
    format!("{} \"{}\"{icon}", button(action).kind.name(), action.label)
}
