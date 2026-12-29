//! The rules of a season.

use serde_json::{Value, json};

use super::*;

fn seasons_of(answer: Value) -> Vec<Season> {
    seasons(wire::read(answer.to_string().as_bytes()).unwrap())
}

fn episodes_of(items: Value) -> Vec<Arc<Episode>> {
    let answer = json!({ "items": items }).to_string();
    let answer = wire::read(answer.as_bytes()).unwrap();
    let episodes = episodes(answer, 2, &Resolver::new("https://s"));
    episodes.into_iter().map(Arc::new).collect()
}

fn episode_of(item: Value) -> Arc<Episode> {
    episodes_of(json!([item])).remove(0)
}

/// Episodes 3 and 4 in one file.
fn folded() -> Value {
    json!({ "content_id": "e3", "episode_number": 3, "episode_number_end": 4, "title": "Pilot",
        "spanned_episodes": [{ "content_id": "e4", "episode_number": 4 }] })
}

#[test]
fn a_series_opens_on_its_play_targets_season_and_never_on_specials_by_itself() {
    let numbers = |numbers: &[i64]| {
        let items: Vec<Value> = numbers
            .iter()
            .map(|n| json!({ "season_number": n }))
            .collect();
        seasons_of(json!({ "items": items }))
    };
    let opening = |all: &[i64], target| opening_season(numbers(all).iter(), target);
    assert_eq!(opening(&[0, 1, 2], Some(2)), Some(2));
    assert_eq!(opening(&[0, 1, 2], Some(0)), Some(1));
    assert_eq!(opening(&[0, 1, 2], Some(9)), Some(1));
    assert_eq!(opening(&[0, 1, 2], None), Some(1));
    assert_eq!(opening(&[0], Some(1)), Some(0));
    assert_eq!(opening(&[], Some(1)), None);
}

#[test]
fn a_seasons_tab_counts_what_is_left_of_a_started_one() {
    let tab = |total: i64, watched: Option<i64>, left: Option<i64>, played: bool| {
        let counts = json!({ "played": played, "watched_count": watched, "unplayed_count": left });
        let season = json!({ "season_number": 1, "episode_count": total, "user_data": counts });
        let tab = seasons_of(json!({ "items": [season] })).remove(0).tab;
        assert_eq!(tab.name, "Season 1");
        let thousands = Grouping::default();
        let (count, spoken) = (tab.count.text(&thousands), tab.count.spoken(&thousands));
        (count, spoken, tab.watched)
    };
    let whole = ("8 episodes".to_owned(), "8 episodes".to_owned(), 0.0);
    for (total, watched, left, count, spoken, share) in [
        (8, Some(2), Some(6), "6 left", "6 episodes left", 0.25),
        (4, Some(3), Some(1), "1 left", "1 episode left", 0.75),
        (1, Some(0), Some(1), "1 episode", "1 episode", 0.0),
        (8, Some(2), None, "6 left", "6 episodes left", 0.25),
        (0, Some(2), Some(1), "1 left", "1 episode left", 0.0),
        (0, None, None, "0 episodes", "0 episodes", 0.0),
        (
            2_568,
            Some(1_284),
            None,
            "1,284 left",
            "1,284 episodes left",
            0.5,
        ),
    ] {
        let expected = (count.to_owned(), spoken.to_owned(), share);
        assert_eq!(tab(total, watched, left, false), expected);
    }
    for (watched, left) in [(Some(0), Some(8)), (Some(8), Some(0)), (None, None)] {
        assert_eq!(tab(8, watched, left, false), whole);
    }
    // Seen is what the server says, whatever it counted.
    for (watched, left) in [(Some(8), Some(0)), (Some(2), Some(6))] {
        assert_eq!(tab(8, watched, left, true), whole);
    }
}

#[test]
fn a_row_plays_every_episode_of_its_file() {
    let rows = episodes_of(json!([{ "content_id": "e1" }, folded(), { "content_id": "" }]));
    assert!(rows[1].plays("e3") && rows[1].plays("e4") && !rows[1].plays("e1"));
    assert_eq!(playing(&rows, "e4"), Some(1));
    assert_eq!((playing(&rows, "e9"), playing(&rows, "")), (None, None));
    // A row of its own wins over the file that also holds it.
    let rows = episodes_of(json!([folded(), { "content_id": "e4" }]));
    assert_eq!(playing(&rows, "e4"), Some(1));
}

#[test]
fn a_season_suggests_the_started_episode_then_the_first_unwatched_one() {
    let row = |played: bool, started: bool| json!({ "user_data": { "played": played, "is_in_progress": started } });
    let suggested = |rows: Value| suggested(&episodes_of(rows));
    let (watched, new) = (row(true, false), row(false, false));
    assert_eq!(suggested(json!([new, watched, row(true, true)])), Some(2));
    assert_eq!(suggested(json!([watched, new, new])), Some(1));
    assert_eq!(suggested(json!([watched, watched])), Some(0));
    assert_eq!(suggested(json!([])), None);
}

#[test]
fn an_episode_is_named_by_its_numbers() {
    assert_eq!(episode_code(Some(1), 2, None), "S01E02");
    assert_eq!(episode_code(Some(12), 15, Some(16)), "S12E15–E16");
    assert_eq!(episode_code(None, 100, Some(100)), "E100");
    assert_eq!(episode_code(Some(0), 3, None), "S00E03");
    assert_eq!(episode_code(Some(12), 104, None), "S12E104");
    assert_eq!(episode_code(None, 9, Some(10)), "E09–E10");
    assert_eq!(episode_code(Some(2), 99, Some(101)), "S02E99–E101");
    // No range: the file ends before it begins.
    assert_eq!(episode_code(Some(1), 5, Some(3)), "S01E05");
    let caption = |item: Value| episode_of(item).rail_caption();
    assert_eq!(caption(folded()), "3–4  Pilot");
    assert_eq!(
        caption(json!({ "episode_number": 3, "title": " A " })),
        "3   A "
    );
    assert_eq!(caption(json!({ "title": " A " })), "S02E00 · A");
    assert_eq!(caption(json!({ "episode_number": -1 })), "S02E-01");
}

#[test]
fn the_hero_names_the_episode_before_its_overview() {
    let row = episode_of(
        json!({ "title": "Pilot", "overview": "Two friends meet.", "air_date": "1997-08-13", "runtime": 72 }),
    );
    assert_eq!(row.synopsis(), "Pilot · Two friends meet.");
    let blanks = synopsis(Some("Pilot \t "), Some(" Two friends meet."));
    assert_eq!(blanks, "Pilot · Two friends meet.");
    assert_eq!(row.facts(), ["Aug 13, 1997", "1h 12m"]);
    let bare = episode_of(json!({}));
    assert!(bare.synopsis().is_empty() && bare.facts().is_empty());
}

#[test]
fn marking_an_episode_clears_where_it_would_resume() {
    let started =
        json!({ "is_in_progress": true, "position_seconds": 60, "duration_seconds": 600 });
    let row = episode_of(json!({ "content_id": "e1", "user_data": started }));
    assert_eq!((row.resume_seconds, row.progress), (Some(60.0), Some(0.1)));
    for played in [true, false] {
        let row = row.with_played(played);
        assert_eq!((row.played, row.is_in_progress), (played, false));
        assert_eq!(
            (row.resume_seconds, row.progress, row.position_seconds),
            (None, None, None)
        );
        assert_eq!(row.duration_seconds, Some(600.0));
    }
}

#[test]
fn a_still_that_could_spoil_gives_way_to_the_series_art() {
    let title = |fields: Value| Title::read(fields.to_string().as_bytes(), "https://s").unwrap();
    let all = json!({ "type": "series", "logo_url": "/logo", "poster_url": "/poster", "backdrop_url": "/wide" });
    let (series, bare) = (title(all), title(json!({ "type": "series" })));
    let poster_only =
        title(json!({ "type": "series", "logo_url": "/logo", "poster_url": "/poster" }));
    let wide_only = title(json!({ "type": "series", "backdrop_url": "/wide" }));

    let rules = |show_title_art, episode_images| WideArtRules {
        show_title_art,
        episode_images,
    };
    let hide = rules(true, EpisodeImages::HideUnwatched);
    let new = episode_of(json!({ "still_url": "/still" }));
    let started =
        episode_of(json!({ "still_url": "/still", "user_data": { "position_seconds": 5 } }));
    // The art as the names of its files: a picture, or a logo and its background.
    let art = |episode: &Episode, series: &Title, rules: &WideArtRules| {
        let name = |address: Option<&Address>| {
            address.map_or(String::new(), |address| {
                address.url().replace("https://s/", "")
            })
        };
        match episode.rail_art(series, rules) {
            RailArt::Picture(picture) => name(Some(picture)),
            RailArt::TitleArt { logo, background } => {
                format!("{} on {}", name(logo), name(background))
            }
            RailArt::None => "none".to_owned(),
        }
    };
    assert_eq!(
        art(&new, &series, &rules(true, EpisodeImages::Show)),
        "still"
    );
    assert_eq!(art(&started, &series, &hide), "still");
    assert_eq!(art(&new, &series, &hide), "logo on wide");
    assert_eq!(art(&new, &poster_only, &hide), "logo on poster");
    assert_eq!(art(&new, &wide_only, &hide), "wide");
    assert_eq!(art(&new, &bare, &hide), "none");
    let no_title_art = rules(false, EpisodeImages::HideUnwatched);
    assert_eq!(art(&new, &series, &no_title_art), " on wide");
    assert_eq!(art(&new, &poster_only, &no_title_art), "none");
}
