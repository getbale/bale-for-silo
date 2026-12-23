//! What the drawing decides; that every field is as C# made it is compared in TitlePageDrawingTests.cs.

use std::sync::Arc;

use serde_json::{Value, json};

use super::*;
use crate::artwork_settings::EpisodeImages;
use crate::catalog::address::Resolver;
use crate::catalog::artwork::WideArtRules;
use crate::catalog::card::Card;
use crate::catalog::episodes::{Episode, Season, episodes, seasons};
use crate::catalog::synopsis_reader::reader_content;
use crate::catalog::wire;

const ART: WideArtRules = WideArtRules {
    show_title_art: true,
    episode_images: EpisodeImages::Show,
};

fn title(answer: Value) -> Title {
    Title::read(answer.to_string().as_bytes(), "https://s").unwrap()
}

fn options(same_clock: bool) -> DrawOptions {
    let options = json!({ "poster_width": 130, "raster_scale": 2, "playback": "English 5.1 · 4K",
        "same_clock": same_clock });
    serde_json::from_value(options).unwrap()
}

fn top(title: &Title) -> Top<'_> {
    Top {
        title,
        play: None,
        episode_scores: None,
        alert: "",
    }
}

fn nothing_else<'a>() -> Sections<'a> {
    Sections {
        episodes: None,
        collections: None,
        similar: &[],
    }
}

fn json_of(drawing: &TitleJson) -> Value {
    serde_json::to_value(drawing).unwrap()
}

/// Each button as "kind: label (detail)".
fn buttons(top: Top, same_clock: bool) -> Vec<String> {
    let drawn = json_of(&TitleJson::top(top, &options(same_clock)));
    let actions = drawn["actions"].as_array().unwrap().iter();
    let button = |action: &Value| {
        let text = |name: &str| action[name].as_str().unwrap_or_default().to_owned();
        let detail = Some(text("detail")).filter(|detail| !detail.is_empty());
        let detail = detail.map(|detail| format!(" ({detail})"));
        format!(
            "{}: {}{}",
            text("kind"),
            text("label"),
            detail.unwrap_or_default()
        )
    };
    actions.map(button).collect()
}

fn episode_rows(items: Value) -> Vec<Arc<Episode>> {
    let answer = json!({ "items": items }).to_string();
    let answer = wire::read(answer.as_bytes()).unwrap();
    let rows = episodes(answer, 3, &Resolver::new("https://s"));
    rows.into_iter().map(Arc::new).collect()
}

fn started(position: f64) -> Value {
    json!({ "position_seconds": position, "duration_seconds": 3600 })
}

#[test]
fn play_resumes_what_was_started_and_start_over_comes_with_it() {
    let movie = title(json!({ "type": "movie", "user_data": started(600.0),
        "videos": [{ "site": "YouTube", "site_key": "k" }] }));
    let rest = ["watchlist: Watchlist", "more: More"];
    let first = [
        "play: Resume (50 min left)",
        "restart: Start Over",
        "trailer: Trailer",
    ];
    assert_eq!(buttons(top(&movie), true), [&first[..], &rest].concat());
    // Another edition has another clock.
    let first = ["play: Play", "trailer: Trailer"];
    assert_eq!(buttons(top(&movie), false), [&first[..], &rest].concat());

    // A series resumes its episode, never what the series itself says.
    let answer = |kind| json!({ "type": kind, "user_data": started(600.0) });
    let rows = episode_rows(
        json!([{ "episode_number": 4, "user_data": started(3598.0) },
        { "episode_number": 5, "episode_number_end": 6, "user_data": started(3541.0) }]),
    );
    let play = |series: &Title, episode: Option<&Episode>| {
        let play = episode.map(PlayEpisode::Row);
        buttons(
            Top {
                play,
                ..top(series)
            },
            true,
        )
        .swap_remove(0)
    };
    let (series, season) = (title(answer("series")), title(answer("season")));
    assert_eq!(play(&series, None), "play: Play");
    assert_eq!(play(&series, Some(&rows[0])), "play: Play S03E04");
    assert_eq!(
        play(&series, Some(&rows[1])),
        "play: Resume S03E05–E06 (1 min left)"
    );
    assert_eq!(play(&season, Some(&rows[0])), "play: Play E04");
}

#[test]
fn an_audiobook_says_that_it_comes_later() {
    let book = title(json!({ "type": " Audiobook", "user_state": { "in_watchlist": true } }));
    let shown = [
        "coming-soon: Audiobooks coming soon",
        "watchlist: Watchlist",
        "more: More",
    ];
    assert_eq!(buttons(top(&book), true), shown);
    let drawn = json_of(&TitleJson::top(top(&book), &options(true)));
    assert_eq!(drawn["actions"][1]["on"], json!(true));
}

#[test]
fn the_trailer_button_prefers_a_video_to_an_extra_and_needs_one_that_plays() {
    let trailer = |extras: Value, videos: Value| {
        let title = title(json!({ "extras": extras, "videos": videos }));
        title.hero_trailer().map(|trailer| trailer.key.clone())
    };
    let extra = |id: &str| json!([{ "content_id": "" }, { "content_id": id }]);
    let videos = json!([{ "site": "youtube", "site_key": "k" }]);
    assert_eq!(
        trailer(extra("x"), videos).as_deref(),
        Some("remote:youtube:k")
    );
    assert_eq!(
        trailer(extra(" a-1 "), json!([])).as_deref(),
        Some("local: a-1 ")
    );
    for bad in ["../x", "a/b", "-", "é1", &"a".repeat(257)] {
        assert_eq!(trailer(extra(bad), json!([])), None, "{bad}");
    }
}

#[test]
fn the_hero_shows_an_episode_with_the_scores_of_its_own_title_only() {
    let series = title(
        json!({ "type": "series", "title": "Alpha: Beta", "overview": "All of it.",
        "tagline": "Tag", "rating_imdb": 7.6, "genres": ["Drama"],
        "cast": [{ "name": "Ann" }] }),
    );
    let rows = episode_rows(json!([{ "title": "Pilot", "overview": "It starts.", "runtime": 50 }]));
    let hero = |episode_scores| {
        let play = Some(PlayEpisode::Row(&rows[0]));
        let shown = Top {
            play,
            episode_scores,
            ..top(&series)
        };
        json_of(&TitleJson::top(shown, &options(true)))["hero"].take()
    };
    let shown = hero(None);
    assert_eq!(
        (&shown["title"], &shown["subtitle"]),
        (&json!("ALPHA"), &json!("BETA"))
    );
    assert_eq!(shown["synopsis"], json!("All of it."));
    assert_eq!(shown["ratings"][0]["text"], json!("7.6"));
    assert_eq!(shown["details"], json!("Starring Ann · English 5.1 · 4K"));
    assert_eq!(shown["credit"], json!("Starring Ann"));
    assert!(shown.get("alert").is_none());

    let shown = hero(Some(&[]));
    assert_eq!(shown["synopsis"], json!("Pilot · It starts."));
    assert_eq!(shown["ratings"], json!([]));
    // The line and the credit stay the series'.
    assert_eq!(shown["metadata"], json!(["Drama"]));
    assert_eq!(shown["credit"], json!("Starring Ann"));

    let read = |episode| serde_json::to_value(reader_content(&series, episode)).unwrap();
    let whole = json!({ "title": "Alpha: Beta", "facts": "Drama · IMDb 7.6", "tagline": "Tag",
        "synopsis": "All of it." });
    assert_eq!(read(None), whole);
    let episode = json!({ "title": "Pilot", "facts": "50 min · Drama · IMDb 7.6", "tagline": null,
        "synopsis": "It starts." });
    assert_eq!(read(Some(PlayEpisode::Row(&rows[0]))), episode);
    assert_eq!(
        serde_json::to_value(reader_content(&title(json!({})), None)).unwrap(),
        json!(null)
    );
}

#[test]
fn an_alert_takes_the_place_of_the_details_line_and_the_credit() {
    let movie = title(json!({ "crew": [{ "name": "Bea", "job": "Director" }] }));
    let shown = Top {
        alert: "Couldn't update that. Try again.",
        ..top(&movie)
    };
    let hero = json_of(&TitleJson::top(shown, &options(true)))["hero"].take();
    assert_eq!(hero["alert"], json!("Couldn't update that. Try again."));
    assert_eq!(
        (&hero["details"], &hero["credit"]),
        (&json!(""), &json!(""))
    );
}

#[test]
fn the_sections_keep_their_order_and_the_empty_ones_are_left_out() {
    let everything = |kind: &str| {
        title(
            json!({ "type": kind, "cast": [{ "name": "Ann" }], "genres": ["Drama"],
            "videos": [{ "site": "YouTube", "site_key": "k" }] }),
        )
    };
    let cards = [Arc::new(Card {
        content_id: "a".into(),
        ..Card::default()
    })];
    let kinds = |title: &Title, cards: &[Arc<Card>]| {
        let collections = Some(CollectionsSection {
            title: "Set",
            cards,
            is_preview: false,
        });
        let sections = Sections {
            collections,
            similar: cards,
            ..nothing_else()
        };
        let drawing = TitleJson::all(top(title), sections, &options(true));
        drawing
            .sections
            .iter()
            .map(|section| section.kind)
            .collect::<Vec<_>>()
    };
    use SectionKind::*;
    let series = [Cast, Collections, Trailers, Related, Details];
    assert_eq!(kinds(&everything("series"), &cards), series);
    let movie = [Cast, Trailers, Collections, Related, Details];
    assert_eq!(kinds(&everything("movie"), &cards), movie);
    assert_eq!(kinds(&everything("season"), &[]), [Cast, Trailers, Details]);
    for alone in ["episode", " Episode", "audiobook"] {
        assert_eq!(kinds(&everything(alone), &cards), [], "{alone}");
    }
    assert_eq!(kinds(&title(json!({ "type": "movie" })), &[]), []);
}

#[test]
fn a_collections_preview_ends_with_explore_all() {
    let movie = title(json!({ "type": "movie" }));
    let cards = [Arc::new(Card {
        content_id: "a".into(),
        ..Card::default()
    })];
    let row = |is_preview| {
        let collections = Some(CollectionsSection {
            title: "Set",
            cards: &cards,
            is_preview,
        });
        let sections = Sections {
            collections,
            ..nothing_else()
        };
        json_of(&TitleJson::all(top(&movie), sections, &options(true)))["sections"][0].take()
    };
    assert_eq!(row(false)["cards"].as_array().unwrap().len(), 1);
    let last = row(true)["cards"][1].take();
    assert_eq!(last["explore"], json!(true));
    assert_eq!(last["id"], json!(sections::EXPLORE_COLLECTION_KEY));
}

#[test]
fn the_episodes_say_whether_they_are_loading_or_there_are_none() {
    let series = title(json!({ "type": "series" }));
    let answer = json!({ "items": [{ "season_number": 3, "episode_count": 2 }] }).to_string();
    let seasons: Vec<Season> = seasons(wire::read(answer.as_bytes()).unwrap());
    let section = |rail: EpisodesSection| {
        let sections = Sections {
            episodes: Some(rail),
            ..nothing_else()
        };
        json_of(&TitleJson::all(top(&series), sections, &options(true)))["sections"][0].take()
    };
    let rail = |seasons| EpisodesSection {
        seasons,
        selected: 0,
        run: Vec::new(),
        art: &ART,
        remember: None,
        remember_slot: None,
        skeletons: (0, 0),
        loading: false,
        empty: false,
    };
    let loading = section(EpisodesSection {
        loading: true,
        ..rail(Vec::new())
    });
    assert_eq!(loading["loading"], json!(true));
    assert!(loading.get("tabs").is_none() && loading.get("selected").is_none());

    let empty = section(EpisodesSection {
        empty: true,
        ..rail(vec![&seasons[0]])
    });
    assert_eq!(empty["empty"], json!("No episodes available"));
    assert_eq!(empty["tabs"][0]["name"], json!("Season 3"));
    assert_eq!(empty["tabs"][0]["number"], json!(3));
    assert!(empty.get("loading").is_none() && empty.get("skeletons_after").is_none());

    let rows = episode_rows(json!([{ "content_id": "e", "episode_number": 1, "title": "Pilot" }]));
    let shown = EpisodesSection {
        run: vec![(0, &rows[0])],
        remember: Some(0),
        skeletons: (0, 2),
        ..rail(vec![&seasons[0]])
    };
    let shown = section(shown);
    assert_eq!(shown["cards"][0]["title"], json!("1  Pilot"));
    assert_eq!(shown["cards"][0]["season"], json!(0));
    assert_eq!(
        (&shown["remember"], &shown["skeletons_after"]),
        (&json!(0), &json!(2))
    );
}
