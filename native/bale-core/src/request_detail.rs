//! Request Detail's state rules (`RequestDetailState.cs`, shared RequestDetailViewModel.kt): the stable primary action,
//! the own-record fallback, follow gating and the details line, all in one snapshot per state.

use serde::{Deserialize, Serialize};

use crate::dotnet::is_blank;
use crate::request_presentation::{
    Copy, Display, MediaState, Progress, Record, detail_title, join_dots, quality_summary,
    record_progress, title_progress,
};

#[derive(Debug, Default, Deserialize)]
pub struct DetailArgs {
    pub availability: Option<String>,
    pub request: Option<MediaState>,
    pub library_content_id: Option<String>,
    pub director: Option<String>,
    /// The first two creators, the ones the credit names.
    pub creators: Vec<Option<String>>,
    pub record: Option<Record>,
    /// The day the own request was made, formatted by C#.
    pub requested_day: Option<String>,
    pub follow_supported: bool,
    pub is_submitting: bool,
    pub is_cancelling: bool,
    pub submission_unconfirmed: bool,
    pub cancel_unconfirmed: bool,
}

/// `RequestPrimaryAction`, as its C# number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(into = "u8")]
#[repr(u8)]
pub enum PrimaryAction {
    Request = 0,
    Submitting = 1,
    Status = 2,
    OpenInLibrary = 3,
}

impl From<PrimaryAction> for u8 {
    fn from(value: PrimaryAction) -> u8 {
        value as u8
    }
}

/// `RequestActionKind`, as its C# number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(into = "u8")]
#[repr(u8)]
pub enum ActionKind {
    Request = 0,
    Requesting = 1,
    RequestAgain = 2,
    OpenInLibrary = 3,
    Status = 4,
    Cancel = 5,
    Follow = 6,
}

impl From<ActionKind> for u8 {
    fn from(value: ActionKind) -> u8 {
        value as u8
    }
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Action {
    pub kind: ActionKind,
    pub label: Copy,
    pub icon: Option<&'static str>,
    pub on: bool,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct DetailSnapshot {
    /// The own record is an ended request (declined or failed).
    pub ended: bool,
    pub progress: Option<Progress>,
    pub opens_library: bool,
    pub primary_action: PrimaryAction,
    pub primary_title: Copy,
    pub can_cancel: bool,
    pub can_follow: bool,
    pub actions: Vec<Action>,
    pub request_facts: Vec<Copy>,
    pub details_line: Copy,
    pub landing_details_line: Copy,
    pub quality: Option<String>,
    pub credit: Option<String>,
}

/// What the decisions share: the title's progress, and the own record with its progress.
struct Facts<'a> {
    args: &'a DetailArgs,
    title: Option<Progress>,
    /// The own record's progress, when the record still stands for this title.
    own: Option<Progress>,
    /// The own record is an active request on its way.
    active: Option<Progress>,
}

impl<'a> Facts<'a> {
    fn new(args: &'a DetailArgs) -> Self {
        let title = title_progress(args.availability.as_deref(), args.request.as_ref());
        let record = args.record.as_ref().map(|r| (r, record_progress(r)));
        let is_active = |record: &Record| record.outcome.as_deref() == Some("active");
        let request_id = args.request.as_ref().and_then(|r| r.request_id.as_deref());
        let own = record
            .as_ref()
            .filter(|(record, _)| {
                let landed = title
                    .as_ref()
                    .is_some_and(|p| p.display == Display::InLibrary);
                let replaced = request_id.is_some_and(|id| Some(id) != record.id.as_deref());
                is_active(record) || !landed && !replaced
            })
            .map(|(_, progress)| progress.clone());
        let active = record
            .as_ref()
            .filter(|(record, progress)| is_active(record) && progress.display.in_motion())
            .map(|(_, progress)| progress.clone());
        Facts {
            args,
            title,
            own,
            active,
        }
    }

    fn ended(&self) -> Option<&Progress> {
        self.own.as_ref().filter(|p| p.display.ended())
    }

    fn progress(&self) -> Option<&Progress> {
        // Two missing ids count as the same request, as in the original.
        let same_request = || {
            let request = self.args.request.as_ref();
            let record = self.args.record.as_ref();
            request.and_then(|r| r.request_id.as_deref()) == record.and_then(|r| r.id.as_deref())
        };
        self.own
            .as_ref()
            .filter(|_| self.active.is_some() || self.ended().is_some() || same_request())
            .or_else(|| {
                self.title
                    .as_ref()
                    .filter(|p| p.display != Display::Unavailable)
            })
    }

    /// The status the pill names.
    fn status(&self) -> Option<&Progress> {
        self.progress().or(self.title.as_ref())
    }

    fn title_is(&self, test: impl FnOnce(Display) -> bool) -> bool {
        self.title.as_ref().is_some_and(|p| test(p.display))
    }

    fn opens_library(&self) -> bool {
        self.title_is(|d| d == Display::InLibrary)
            && !is_blank(self.args.library_content_id.as_deref())
    }

    fn primary_action(&self) -> PrimaryAction {
        let requestable = self.args.request.as_ref().and_then(|r| r.requestable) == Some(true);
        if self.opens_library() {
            PrimaryAction::OpenInLibrary
        } else if self.args.is_submitting {
            PrimaryAction::Submitting
        } else if self.args.submission_unconfirmed
            || self.title_is(|d| !(d.ended() && requestable))
            || self.active.is_some()
        {
            PrimaryAction::Status
        } else {
            PrimaryAction::Request
        }
    }

    fn primary_title(&self) -> Copy {
        match self.primary_action() {
            PrimaryAction::OpenInLibrary => "Open in Library".into(),
            PrimaryAction::Submitting => "Requesting…".into(),
            PrimaryAction::Request if self.ended().is_none() => "Request".into(),
            PrimaryAction::Request => "Request Again".into(),
            PrimaryAction::Status if self.args.submission_unconfirmed => "Not confirmed yet".into(),
            PrimaryAction::Status => self.status().map_or_else(|| "Unavailable".into(), title_of),
        }
    }

    /// Whether the row offers Cancel; it stays while a cancellation is in flight (PM-Req-3).
    fn shows_cancel(&self) -> bool {
        !self.args.cancel_unconfirmed
            && self.args.record.as_ref().is_some_and(|record| {
                record.id.as_deref().is_some_and(|id| !id.is_empty())
                    && record_progress(record).display == Display::Pending
            })
    }

    /// Someone else asked for this title.
    fn requested_by_other(&self) -> bool {
        self.args.request.as_ref().is_some_and(|request| {
            request.requested_by_viewer != Some(true)
                && request.reason.as_deref() == Some("already_requested")
        })
    }

    fn can_follow(&self) -> bool {
        self.args.follow_supported
            && self.requested_by_other()
            && self.args.request.as_ref().and_then(|r| r.requestable) != Some(true)
            && self.title_is(|d| !matches!(d, Display::InLibrary | Display::Unavailable))
    }

    /// The action row (ui-pages.md B.2 item 11): the first place, then Cancel request or Notify me.
    fn actions(&self) -> Vec<Action> {
        let action = |kind, label| Action {
            kind,
            label,
            icon: None,
            on: false,
        };
        let title = self.primary_title();
        let mut actions = vec![match self.primary_action() {
            PrimaryAction::OpenInLibrary => action(ActionKind::OpenInLibrary, title),
            PrimaryAction::Submitting => action(ActionKind::Requesting, title),
            PrimaryAction::Request if self.ended().is_none() => action(ActionKind::Request, title),
            PrimaryAction::Request => action(ActionKind::RequestAgain, title),
            PrimaryAction::Status => Action {
                icon: Some(self.status_icon()),
                ..action(ActionKind::Status, title)
            },
        }];
        if self.shows_cancel() {
            actions.push(action(ActionKind::Cancel, "Cancel request".into()));
        } else if self.can_follow() {
            let on = self.args.request.as_ref().and_then(|r| r.following) == Some(true);
            let label = if on {
                "Stop notifying me"
            } else {
                "Notify me when available"
            };
            actions.push(Action {
                on,
                ..action(ActionKind::Follow, label.into())
            });
        }
        actions
    }

    fn status_icon(&self) -> &'static str {
        if self.args.submission_unconfirmed {
            return "clock";
        }
        match self.status().map(|p| p.display) {
            Some(Display::Pending) => "clock",
            Some(Display::OnTheWay) => "download",
            _ => "info",
        }
    }

    fn quality(&self) -> Option<String> {
        let record = self.args.record.as_ref()?;
        quality_summary(record.targets.as_deref().unwrap_or_default())
    }

    /// The details line's parts after the credit: an own request's day and qualities; an ended request's status and
    /// reason; someone else's "Requested by another member".
    fn request_facts(&self) -> Vec<Copy> {
        if let Some(ended) = self.ended() {
            return vec![title_of(ended)];
        }
        if self.active.is_some() {
            let requested = match &self.args.requested_day {
                Some(day) => format!("Requested {day}").into(),
                None => "Requested".into(),
            };
            return std::iter::once(requested)
                .chain(self.quality().map(Copy::from))
                .collect();
        }
        match &self.title {
            Some(title) if title.display.ended() => vec![title_of(title)],
            Some(title) if title.display.in_motion() && self.requested_by_other() => {
                vec!["Requested by another member".into()]
            }
            _ => Vec::new(),
        }
    }

    /// The Requests landing's line also has the status that Detail shows on its action pill.
    fn landing_facts(&self) -> Vec<Copy> {
        match (self.progress(), &self.active) {
            (Some(progress), _) if progress.display == Display::InLibrary => {
                vec![title_of(progress)]
            }
            (_, Some(active)) => vec![title_of(active), self.quality().unwrap_or_default().into()],
            _ => self.request_facts(),
        }
    }

    fn credit(&self) -> Option<String> {
        let director = self.args.director.as_deref();
        if let Some(director) = director.filter(|_| !is_blank(director)) {
            return Some(format!("Directed by {director}"));
        }
        let names: Vec<&str> = self
            .args
            .creators
            .iter()
            .take(2)
            .map(|name| name.as_deref().unwrap_or_default())
            .collect();
        (!names.is_empty()).then(|| format!("Created by {}", names.join(", ")))
    }
}

fn title_of(progress: &Progress) -> Copy {
    detail_title(
        progress.display,
        &progress.long_label,
        progress.reason.as_deref(),
    )
}

pub fn snapshot(args: &DetailArgs) -> DetailSnapshot {
    let facts = Facts::new(args);
    let credit = facts.credit();
    let credit_part = Copy::from(credit.clone().unwrap_or_default());
    let line = |parts: &[Copy]| join_dots(std::iter::once(&credit_part).chain(parts));
    let request_facts = facts.request_facts();
    DetailSnapshot {
        ended: facts.ended().is_some(),
        progress: facts.progress().cloned(),
        opens_library: facts.opens_library(),
        primary_action: facts.primary_action(),
        primary_title: facts.primary_title(),
        can_cancel: !args.is_cancelling && facts.shows_cancel(),
        can_follow: facts.can_follow(),
        actions: facts.actions(),
        details_line: line(&request_facts),
        landing_details_line: line(&facts.landing_facts()),
        request_facts,
        quality: facts.quality(),
        credit,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(json: &str) -> DetailSnapshot {
        let mut value = serde_json::json!({
            "creators": [], "follow_supported": true, "is_submitting": false, "is_cancelling": false,
            "submission_unconfirmed": false, "cancel_unconfirmed": false,
        });
        let fields: serde_json::Value = serde_json::from_str(json).unwrap();
        for (name, field) in fields.as_object().unwrap() {
            value[name] = field.clone();
        }
        snapshot(&serde_json::from_value(value).unwrap())
    }

    #[test]
    fn an_active_record_outlives_another_request_id_and_an_ended_one_does_not() {
        let active = of(r#"{"request":{"request_id":"b","requestable":true},
            "record":{"id":"a","outcome":"active","state":"pending"}}"#);
        assert_eq!(active.primary_action, PrimaryAction::Status);
        assert!(active.can_cancel);
        let ended = of(r#"{"request":{"request_id":"b","requestable":true},
            "record":{"id":"a","outcome":"declined","state":"declined"}}"#);
        assert!(!ended.ended && ended.progress.is_none());
        assert_eq!(ended.primary_title.text, "Request");
    }

    #[test]
    fn two_missing_ids_are_the_same_request() {
        let snapshot = of(r#"{"request":{"requestable":true},"record":{"state":"cancelled"}}"#);
        assert_eq!(
            snapshot.progress.map(|p| p.display),
            Some(Display::Unavailable)
        );
        let other =
            of(r#"{"request":{"requestable":true},"record":{"id":"a","state":"cancelled"}}"#);
        assert_eq!(other.progress, None);
    }

    #[test]
    fn cancel_stays_in_the_row_while_it_cancels() {
        let snapshot = of(
            r#"{"is_cancelling":true,"record":{"id":"a","outcome":"active","state":"pending"}}"#,
        );
        assert!(!snapshot.can_cancel);
        assert_eq!(snapshot.actions[1].kind, ActionKind::Cancel);
    }

    #[test]
    fn the_credit_names_two_creators_when_there_is_no_director() {
        let credit = |json| of(json).credit;
        assert_eq!(
            credit(r#"{"director":" ","creators":["A",null,"C"]}"#).as_deref(),
            Some("Created by A, ")
        );
        assert_eq!(credit(r#"{"director":" "}"#), None);
    }
}
