//! silo-android's CatalogSortTest.kt and TvLibraryBrowseFacets.kt: the sorts of each kind of list, the values of the
//! facets, and a library's kept choices.

use serde_json::{Value, json};

use super::*;

const ALL_RATINGS: [&str; 4] = ["imdb", "tmdb", "rt_critic", "rt_audience"];

fn library(media_type: Option<&str>) -> Source {
    Source::Library {
        library_id: "7".to_owned(),
        title: "Library".to_owned(),
        media_type: media_type.map(str::to_owned),
    }
}

fn collection(media_scope: Option<&str>) -> Source {
    Source::Collection {
        id: "12".to_owned(),
        title: "Collection".to_owned(),
        user_collection: false,
        library_id: Some("7".to_owned()),
        media_scope: media_scope.map(str::to_owned),
        library_type: None,
    }
}

fn watchlist() -> Source {
    serde_json::from_value(json!({ "kind": "personal", "list": "watchlist" })).unwrap()
}

fn options(source: &Source, filter: &Filter, ratings: &[&str]) -> Vec<SortOption> {
    let ratings: Vec<_> = ratings.iter().map(|rating| (*rating).to_owned()).collect();
    sort_options(source, filter, &ratings)
}

fn labels(source: &Source, ratings: &[&str]) -> Vec<&'static str> {
    let options = options(source, &by_date_added(), ratings).into_iter();
    options.map(|option| option.label).collect()
}

fn fields(source: &Source, ratings: &[&str]) -> Vec<&'static str> {
    let options = options(source, &by_date_added(), ratings).into_iter();
    options.map(|option| option.field).collect()
}

#[test]
fn a_library_lists_the_sorts_of_its_kind() {
    let series = [
        "Title",
        "Date Added",
        "Release Date",
        "Latest Episode Air Date",
        "Latest Episode Added",
        "Year",
        "Content Rating",
        "Duration",
        "IMDb Rating",
        "TMDB Rating",
        "RT Critic Rating",
        "RT Audience Rating",
        "Resolution",
        "Bitrate",
        "Progress",
        "Date Viewed",
        "Plays",
    ];
    assert_eq!(labels(&library(Some("series")), &ALL_RATINGS), series);
    let movies = series.iter().filter(|label| !label.starts_with("Latest"));
    assert_eq!(
        labels(&library(Some("movie")), &ALL_RATINGS),
        movies.copied().collect::<Vec<_>>()
    );
    let audiobooks = [
        "Title",
        "Date Added",
        "Release Date",
        "Year",
        "Duration",
        "Bitrate",
        "Progress",
        "Date Viewed",
        "Plays",
        "Author",
        "Narrator",
        "Series",
    ];
    assert_eq!(
        labels(&library(Some("audiobook")), &ALL_RATINGS),
        audiobooks
    );
    // A library of several kinds: what all of them have.
    let mixed = fields(&library(None), &ALL_RATINGS);
    assert!(
        ["latest_episode_added", "last_air_date", "author"]
            .iter()
            .all(|field| !mixed.contains(field))
    );
    assert!(mixed.contains(&"rating_rt_critic"));
}

#[test]
fn rotten_tomatoes_is_offered_while_the_server_shows_it() {
    let series = library(Some("series"));
    let has = |ratings: &[&str], field| fields(&series, ratings).contains(&field);
    assert!(!has(&["imdb", "tmdb"], "rating_rt_critic"));
    assert!(!has(&[], "rating_rt_audience"));
    assert!(has(&["rt_critic"], "rating_rt_critic") && !has(&["rt_critic"], "rating_rt_audience"));
    // The others are always there.
    assert!(has(&[], "rating_imdb") && has(&[], "rating_tmdb"));
    assert!(fields(&watchlist(), &ALL_RATINGS).contains(&"rating_rt_critic"));
}

#[test]
fn saved_lists_and_collections_begin_with_their_own_order_and_leave_out_what_a_viewer_did() {
    let saved = [
        "Recently Saved",
        "Title",
        "Date Added",
        "Release Date",
        "Latest Episode Air Date",
        "Latest Episode Added",
        "Year",
        "Content Rating",
        "Duration",
        "IMDb Rating",
        "TMDB Rating",
        "Resolution",
        "Bitrate",
        "Author",
        "Narrator",
        "Series",
    ];
    assert_eq!(labels(&watchlist(), &[]), saved);
    let collection = collection(Some("series"));
    let labels = labels(&collection, &ALL_RATINGS);
    assert_eq!((labels[0], labels.len()), ("Collection Order", 15));
    for viewers in ["progress", "date_viewed", "plays"] {
        assert!(
            !fields(&collection, &[]).contains(&viewers)
                && !fields(&watchlist(), &[]).contains(&viewers)
        );
        assert!(fields(&library(Some("series")), &[]).contains(&viewers));
    }
}

#[test]
fn the_sort_in_use_stays_listed_where_it_would_not_be_offered() {
    for (source, field) in [
        (library(Some("movie")), "latest_episode_added"),
        (library(Some("series")), "rating_rt_critic"),
        (watchlist(), "rating_rt_critic"),
    ] {
        let listed = options(&source, &sorted(field), &[]);
        assert!(listed.iter().any(|option| option.field == field));
        assert!(!fields(&source, &[]).contains(&field));
    }
}

#[test]
fn a_new_sort_starts_in_its_own_direction_and_turns_around_when_chosen_again() {
    let expected = [
        ("title", "A–Z", "Z–A"),
        ("added_at", "Newest", "Oldest"),
        ("release_date", "Newest", "Oldest"),
        ("last_air_date", "Newest", "Oldest"),
        ("latest_episode_added", "Newest", "Oldest"),
        ("year", "Newest", "Oldest"),
        ("content_rating", "A–Z", "Z–A"),
        ("runtime", "Longest", "Shortest"),
        ("rating_imdb", "Highest", "Lowest"),
        ("rating_tmdb", "Highest", "Lowest"),
        ("rating_rt_critic", "Highest", "Lowest"),
        ("rating_rt_audience", "Highest", "Lowest"),
        ("resolution", "Highest", "Lowest"),
        ("bitrate", "Highest", "Lowest"),
        ("progress", "Highest", "Lowest"),
        ("date_viewed", "Newest", "Oldest"),
        ("plays", "Most", "Fewest"),
        ("author", "A–Z", "Z–A"),
        ("narrator", "A–Z", "Z–A"),
        ("series", "A–Z", "Z–A"),
    ];
    let known: Vec<_> = FIELDS.iter().map(|field| field.wire).collect();
    assert_eq!(expected.map(|(field, ..)| field).to_vec(), known);
    let source = library(None);
    for (field, first, second) in expected {
        let option = options(&source, &sorted(field), &[]);
        let option = option.iter().find(|option| option.field == field).unwrap();
        let chosen = sorted_by(&keeping_order(), option);
        assert_eq!(sort_labels(&source, &chosen).1, first, "{field}");
        assert_eq!(
            sort_labels(&source, &sorted_by(&chosen, option)).1,
            second,
            "{field}"
        );
    }
}

#[test]
fn the_lists_own_order_has_no_direction() {
    let source = watchlist();
    let own = options(&source, &keeping_order(), &[])[0];
    let filter = sorted_by(&by_date_added(), &own);
    assert_eq!((filter.sort.as_str(), filter.descending), ("", false));
    assert_eq!(sort_labels(&source, &filter), ("Recently Saved", "Default"));
    assert_eq!(
        sort_labels(&collection(None), &filter),
        ("Collection Order", "Default")
    );
    assert_eq!(sorted_by(&filter, &own), filter);
}

#[test]
fn a_facet_offers_what_the_server_has_and_what_is_fixed() {
    let offered = Facets {
        genres: vec!["Drama".to_owned()],
        resolutions: vec!["4K".to_owned()],
        ..Facets::default()
    };
    let choices = |facet: Facet| facet.choices(Some(&offered));
    let of = |value: &str, label: &str| (value.to_owned(), label.to_owned());
    assert_eq!(choices(Facet::Genre), [of("Drama", "Drama")]);
    assert_eq!(choices(Facet::Resolution), [of("4K", "4K")]);
    assert!(choices(Facet::Studio).is_empty());
    let decades = Facet::Decade.choices(None);
    assert_eq!(
        (decades.len(), &decades[0], &decades[6]),
        (7, &of("2020", "2020s"), &of("1960", "1960s"))
    );
    assert_eq!(
        Facet::DynamicRange.choices(None),
        [of("hdr", "HDR"), of("dolby_vision", "Dolby Vision")]
    );
    assert_eq!(
        Facet::WatchStatus.choices(None)[1],
        of("in_progress", "In Progress")
    );
    let books: Vec<_> = Facet::of_type(Some("audiobook"))
        .iter()
        .map(|facet| facet.title())
        .collect();
    assert_eq!(
        books,
        [
            "Genre",
            "Author",
            "Narrator",
            "Series",
            "Decade",
            "Watch Status"
        ]
    );
}

#[test]
fn a_facet_takes_several_values_but_the_watch_status_one() {
    let mut filter = by_date_added();
    for value in ["Drama", "Action"] {
        Facet::Genre.toggle(&mut filter, value);
    }
    for value in ["watched", "in_progress"] {
        Facet::WatchStatus.toggle(&mut filter, value);
    }
    // The order they were chosen in does not make another filter.
    assert_eq!(Facet::Genre.chosen(&filter), ["Action", "Drama"]);
    assert_eq!(Facet::WatchStatus.chosen(&filter), ["in_progress"]);
    assert_eq!(active_facets(&filter), 2);
    Facet::WatchStatus.toggle(&mut filter, "in_progress");
    assert_eq!(active_facets(&filter), 1);
    Facet::Genre.clear(&mut filter);
    assert_eq!(filter, by_date_added());
    assert!(!can_clear(&filter));
    filter.match_all = false;
    assert!(can_clear(&filter));
}

fn kept_as(json: &Value, media_type: &str) -> Option<Filter> {
    kept(Some(&json.to_string()), Some(media_type))
}

#[test]
fn kept_choices_come_back_as_they_were() {
    let mut filter = sorted("title");
    filter.descending = false;
    filter.match_all = false;
    Facet::Genre.toggle(&mut filter, "Sci-Fi & Fantasy");
    Facet::Decade.toggle(&mut filter, "2010");
    let json = serde_json::to_value(&filter).unwrap();
    // As the versions before wrote it.
    let expected = json!({ "sort": "title", "descending": false, "matchAll": false,
        "facets": { "Decade": ["2010"], "Genre": ["Sci-Fi & Fantasy"] } });
    assert_eq!(json, expected);
    assert_eq!(kept_as(&json, "movie"), Some(filter));
}

#[test]
fn a_kept_sort_this_client_knows_stays_in_use() {
    for (stored, media_type, field) in [
        ("rating_imdb", "movie", "rating_imdb"),
        // Names of earlier versions.
        ("rating", "movie", "rating_imdb"),
        ("sort_title", "movie", "title"),
        ("recently_added", "movie", "added_at"),
        (" Latest_Episode_Added ", "movie", "latest_episode_added"),
        ("rating_rt_critic", "series", "rating_rt_critic"),
        // One it doesn't know, and none.
        ("shuffle_seed", "series", "added_at"),
        ("", "series", "added_at"),
    ] {
        let json = json!({ "sort": stored, "descending": false, "matchAll": true, "facets": {} });
        let filter = kept_as(&json, media_type).unwrap();
        assert_eq!(
            (filter.sort.as_str(), filter.descending),
            (field, false),
            "{stored}"
        );
    }
}

#[test]
fn kept_values_that_mean_nothing_here_are_left_out() {
    let json = json!({ "sort": "title", "descending": true, "matchAll": true, "facets": {
        "Genre": ["Drama", "", null, "Drama", "Action"], "Author": ["Someone"], "Unknown": ["x"], "Studio": [] } });
    let filter = kept_as(&json, "movie").unwrap();
    assert_eq!(Facet::Genre.chosen(&filter), ["Action", "Drama"]);
    assert_eq!(filter.facets.len(), 1);
    // They belong to audiobooks.
    assert_eq!(active_facets(&kept_as(&json, "audiobook").unwrap()), 2);
}

#[test]
fn choices_that_cannot_be_read_are_none() {
    assert_eq!(kept(None, None), None);
    for text in [
        "",
        "invalid",
        "{}",
        r#"{"sort":"title","descending":true,"matchAll":true}"#,
    ] {
        assert_eq!(kept(Some(text), None), None, "{text}");
    }
}

#[test]
fn a_letter_and_its_entry_belong_together() {
    assert_eq!(letter_prefix(0), None);
    assert_eq!(letter_prefix(1).as_deref(), Some("#"));
    assert_eq!(letter_prefix(2).as_deref(), Some("A"));
    assert_eq!(letter_prefix(LETTERS - 1).as_deref(), Some("Z"));
    assert_eq!(letter_prefix(LETTERS), None);
    for entry in 0..LETTERS {
        assert_eq!(letter_of(letter_prefix(entry).as_deref()), entry);
    }
}
