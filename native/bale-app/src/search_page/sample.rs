//! The debug server's Search (`POST /show/search-request/…`): each state with titles to request, on any server. The page is
//! the real one; only what its calls find is made up, and nothing opens from it.

#[cfg(any(test, feature = "debug-probes"))]
use bale_core::api::ApiError;
#[cfg(any(test, feature = "debug-probes"))]
use bale_core::grid_calls::{self, Cards, FoundPerson};
#[cfg(any(test, feature = "debug-probes"))]
use bale_core::request_calls;

use super::filter::Filter;
#[cfg(any(test, feature = "debug-probes"))]
use super::{Answer, Call};
use super::{Event, SearchPage, Step};
#[cfg(any(test, feature = "debug-probes"))]
use crate::host::{Request, ToastKind};

/// What it finds besides titles to request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sample {
    /// A row of results; with the filter Movies more than one.
    Some,
    /// Nothing at all.
    None,
    /// People, but no results.
    People,
    /// As the first, with the filter "Request" chosen.
    Filter,
}

/// Who may request titles there.
const VIEWER: u64 = 0;

impl SearchPage {
    pub fn sample(sample: Sample) -> Self {
        Self {
            text: "Harbor".to_owned(),
            chosen: match sample {
                Sample::Filter => Filter::ToRequest,
                _ => super::ALL,
            },
            sample: Some(sample),
            ..Self::default()
        }
    }

    /// Who may request titles on this page. `viewer`: what the session says of it.
    pub(super) fn requester(&self, viewer: Option<u64>) -> Option<u64> {
        self.sample.map(|_| VIEWER).or(viewer)
    }

    #[cfg(any(test, feature = "debug-probes"))]
    pub(super) fn take_steps(&mut self) -> Vec<Step> {
        let steps = std::mem::take(&mut self.steps);
        let Some(of) = self.sample else {
            return steps;
        };
        let steps = steps.into_iter().filter_map(|step| match step {
            Step::Call(call) => {
                let call = Box::new(call);
                Some(Step::Call(Call::Sample { of, call }))
            }
            Step::ReadAhead(_) => None,
            Step::Ask(
                Request::Title { .. } | Request::RequestTitle { .. } | Request::Person { .. },
            ) => Some(Step::Ask(Request::Toast {
                text: "Sample page: nothing was opened".to_owned(),
                kind: ToastKind::Info,
            })),
            step => Some(step),
        });
        steps.collect()
    }

    #[cfg(not(any(test, feature = "debug-probes")))]
    pub(super) fn take_steps(&mut self) -> Vec<Step> {
        std::mem::take(&mut self.steps)
    }
}

/// The answer to a sample's call is one to the call in it.
#[cfg(any(test, feature = "debug-probes"))]
pub(super) fn unwrapped(event: Event) -> Event {
    match event {
        Event::Answered {
            call: Call::Sample { call, .. },
            answer,
        } => Event::Answered {
            call: *call,
            answer,
        },
        event => event,
    }
}

#[cfg(not(any(test, feature = "debug-probes")))]
pub(super) fn unwrapped(event: Event) -> Event {
    event
}

/// What a sample finds. A change of a card is refused.
#[cfg(any(test, feature = "debug-probes"))]
pub(super) fn answer(sample: Sample, call: &Call) -> Result<Answer, ApiError> {
    let has_results = matches!(sample, Sample::Some | Sample::Filter);
    match call {
        Call::Libraries => Ok(Answer::Libraries(Some(vec!["movies".into(), "tv".into()]))),
        Call::Titles {
            cards: Cards::Titles { source, .. },
            ..
        } => {
            let is_long = matches!(source, grid_calls::Source::Search { media_type, .. }
                if media_type.as_deref() == Some("movie"));
            let count = match (has_results, is_long) {
                (false, _) => 0,
                (true, false) => 3,
                (true, true) => 12,
            };
            grid_calls::sample_titles(source, count).map(Answer::Titles)
        }
        Call::People { .. } => {
            let count = if sample == Sample::People { 3 } else { 0 };
            let people = (1..=count).map(|number| FoundPerson {
                id: format!("sample-{number}"),
                name: format!("Sample Person {number}"),
                photo: None,
            });
            Ok(Answer::People(people.collect()))
        }
        Call::ToRequest { .. } => request_calls::sample_search().map(Answer::ToRequest),
        _ => Err(ApiError::OtherQuery),
    }
}
