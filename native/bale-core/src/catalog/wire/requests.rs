//! What Requests reads of the server (`request_calls.rs`). Its lists are [`Every`]: a list with an entry that can't be
//! read is refused or drawn as today, never quietly shortened.

use super::*;

wire_object! {
    /// GET /requests/status (`FeatureStatus`).
    RequestsStatus {
        requests_enabled = "requests_enabled": bool,
        allowed = "allowed": bool,
        state = "state": FeatureState,
        follow_supported = "follow_supported": bool,
        remove_failed_supported = "remove_failed_supported": bool,
    }
}

/// `FeatureStatus_state`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeatureState {
    Available,
    Disabled,
    NotConfigured,
    Unsupported,
}

impl FeatureState {
    const ALL: [Self; 4] = [
        Self::Available,
        Self::Disabled,
        Self::NotConfigured,
        Self::Unsupported,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Available => "available",
            Self::Disabled => "disabled",
            Self::NotConfigured => "not_configured",
            Self::Unsupported => "unsupported",
        }
    }
}

impl Wire for FeatureState {
    fn text(value: Cow<'_, str>) -> Option<Self> {
        // The generated client reads names without case or surrounding space.
        let mut states = Self::ALL.into_iter();
        states.find(|state| value.trim().eq_ignore_ascii_case(state.name()))
    }
}

wire_object! {
    /// GET /requests/discover (`DiscoverSectionCollection`).
    Discovery {
        items = "items": Every<DiscoverSection>,
        row_order = "row_order": Every<DiscoverRow>,
    }
}

wire_object! {
    DiscoverSection {
        key = "key": String,
        title = "title": String,
        results = "results": Every<RequestResult>,
    }
}

wire_object! {
    /// `DiscoverRowRef`: a row's place in the admin's layout.
    DiscoverRow {
        key = "key": String,
        kind = "type": String,
    }
}

wire_object! {
    /// `RequestMediaResult`: a title that can be asked for.
    RequestResult {
        media_type = "media_type": String,
        tmdb_id = "tmdb_id": i64,
        title = "title": String,
        year = "year": i64,
        overview = "overview": String,
        poster_path = "poster_path": String,
        backdrop_path = "backdrop_path": String,
        vote_average = "vote_average": f64,
        availability = "availability": String,
        library_content_id = "library_content_id": String,
        request = "request": RequestState,
    }
}

wire_object! {
    /// GET /requests/search (`RequestMediaPage`).
    FoundPage {
        total_pages = "total_pages": i64,
        results = "results": Every<RequestResult>,
    }
}

wire_object! {
    /// `RequestMediaState`: how a title stands with the server; also the answer to a follow.
    RequestState {
        state = "state": String,
        status = "status": String,
        reason = "reason": String,
        requestable = "requestable": bool,
        requested_by_viewer = "requested_by_viewer": bool,
        request_id = "request_id": String,
        following = "following": bool,
    }
}

wire_object! {
    /// GET /requests/detail/{type}/{id} (`RequestMediaDetail`).
    RequestDetail {
        media_type = "media_type": String,
        tmdb_id = "tmdb_id": i64,
        tvdb_id = "tvdb_id": i64,
        imdb_id = "imdb_id": String,
        title = "title": String,
        year = "year": i64,
        overview = "overview": String,
        poster_path = "poster_path": String,
        backdrop_path = "backdrop_path": String,
        content_rating = "content_rating": String,
        runtime = "runtime": i64,
        number_of_seasons = "number_of_seasons": i64,
        genres = "genres": Vec<String>,
        vote_average = "vote_average": f64,
        director = "director": String,
        creators = "creators": Every<String>,
        availability = "availability": String,
        library_content_id = "library_content_id": String,
        request = "request": RequestState,
        recommendations = "recommendations": Every<RequestResult>,
    }
}

wire_object! {
    /// GET /requests/mine (`MediaRequestCollection`).
    OwnRequests {
        items = "items": Every<MediaRequest>,
        page = "page": PagePosition,
    }
}

wire_object! {
    /// A request of the viewer's own; also the answer to a new one and to a cancellation.
    MediaRequest {
        id = "id": String,
        media_type = "media_type": String,
        tmdb_id = "tmdb_id": i64,
        title = "title": String,
        year = "year": i64,
        overview = "overview": String,
        poster_path = "poster_path": String,
        backdrop_path = "backdrop_path": String,
        library_content_id = "library_content_id": String,
        state = "state": String,
        status = "status": String,
        outcome = "outcome": String,
        outcome_reason = "outcome_reason": String,
        last_error = "last_error": String,
        targets = "targets": Every<RequestTarget>,
        created_at = "created_at": Stamp,
        updated_at = "updated_at": Stamp,
    }
}

wire_object! {
    /// One quality of a request.
    RequestTarget {
        quality = "quality": String,
        status = "status": String,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_features_state_reads_as_the_generated_client_reads_a_name() {
        let state = |text: &str| {
            let answer = format!("{{\"state\": {text}}}");
            read::<RequestsStatus>(answer.as_bytes()).unwrap().state
        };
        assert_eq!(state("\"available\""), Some(FeatureState::Available));
        assert_eq!(
            state("\" Not_Configured \""),
            Some(FeatureState::NotConfigured)
        );
        assert_eq!(state("\"UNSUPPORTED\""), Some(FeatureState::Unsupported));
        for other in ["\"soon\"", "\"\"", "null", "true", "1", "{}"] {
            assert_eq!(state(other), None, "{other}");
        }
    }

    #[test]
    fn an_entry_that_cant_be_read_keeps_its_place() {
        let answer = br#"{ "items": [{ "id": "a", "targets": [null, { "quality": "4K" }] }, 7, null], "page": [] }"#;
        let answer: OwnRequests = read(answer).unwrap();
        let items = answer.items.unwrap().0;
        assert_eq!(items.len(), 3);
        assert!(answer.page.is_none() && items[1].id.is_none() && items[2].id.is_none());
        let targets = &items[0].targets.as_ref().unwrap().0;
        assert_eq!(targets.len(), 2);
        assert!(targets[0].quality.is_none() && targets[1].quality.as_deref() == Some("4K"));
    }
}
