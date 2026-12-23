//! Between the server's answers and the rules (`request_presentation.rs`, `request_rows.rs`, `request_detail.rs`).

use std::sync::Arc;

use super::own_requests::OwnRequest;
use crate::catalog::wire::requests::{Discovery, RequestResult, RequestState};
use crate::dotnet::char_to_upper_invariant;
use crate::request_presentation::{Copy, MediaResult, MediaState};
use crate::request_rows::{Discover, RowRef, RowsArgs, Section};

pub fn media_state(state: &RequestState) -> MediaState {
    MediaState {
        state: state.state.clone(),
        status: state.status.clone(),
        reason: state.reason.clone(),
        requestable: state.requestable,
        requested_by_viewer: state.requested_by_viewer,
        request_id: state.request_id.clone(),
        following: state.following,
    }
}

/// What `request_rows::rows` puts in rows; its answer names places in `own` and `discovery`.
pub fn rows_arguments(own: &[Arc<OwnRequest>], discovery: &Discovery) -> RowsArgs {
    let sections = discovery.items.iter().flat_map(|sections| &sections.0);
    let sections = sections.map(|section| Section {
        key: section.key.clone(),
        title: section.title.clone(),
        results: section
            .results
            .as_ref()
            .map(|results| results.0.iter().map(media_result).collect()),
    });
    let row_order = discovery.row_order.as_ref().map(|order| {
        let row = |row: &crate::catalog::wire::requests::DiscoverRow| RowRef {
            key: row.key.clone(),
            kind: row.kind.clone(),
        };
        order.0.iter().map(row).collect()
    });
    RowsArgs {
        mine: own.iter().map(|own| own.record.clone()).collect(),
        created: own.iter().map(|own| own.created()).collect(),
        discover: Discover {
            items: Some(sections.collect()),
            row_order,
        },
    }
}

fn media_result(result: &RequestResult) -> MediaResult {
    MediaResult {
        media_type: result.media_type.clone(),
        tmdb_id: result.tmdb_id,
        availability: result.availability.clone(),
        request: result.request.as_ref().map(media_state),
    }
}

/// A text with its capital letters, which don't follow the console's language.
pub fn text_of(copy: &Copy) -> String {
    let mut at = 0;
    let letter = |letter: char| {
        let is_capital = copy.capitals.contains(&at);
        at += letter.len_utf16();
        if is_capital {
            char_to_upper_invariant(letter)
        } else {
            letter
        }
    };
    copy.text.chars().map(letter).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::request_presentation::{Display, detail_title};

    #[test]
    fn a_servers_own_reason_gets_its_capital_after_other_words() {
        let title = detail_title(Display::Failed, &"😀 failed".into(), Some(" élan (ı) "));
        assert_eq!(text_of(&title), "😀 failed · Élan (ı)");
        assert_eq!(text_of(&"queued".into()), "queued");
    }
}
