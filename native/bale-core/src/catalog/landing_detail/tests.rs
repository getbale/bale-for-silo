use serde_json::json;

use super::*;
use crate::catalog::ratings::DisplayRating;

fn rating(source: &'static str, name: &'static str, display: &str) -> DisplayRating {
    DisplayRating {
        source: source.into(),
        name: name.into(),
        display: display.into(),
    }
}

fn texts(list: &[&str]) -> Vec<String> {
    list.iter().map(|text| (*text).to_owned()).collect()
}

fn metadata(rating_label: Option<&str>, leading: &[&str], trailing: &[&str]) -> Metadata {
    Metadata {
        content_rating: rating_label.map(str::to_owned),
        leading: texts(leading),
        ratings: vec![rating("tmdb", "TMDB", "7.5")],
        trailing: texts(trailing),
    }
}

fn card(kind: &str, metadata: Option<Metadata>) -> Card {
    Card {
        content_id: "a".into(),
        kind: kind.into(),
        title: "Title".into(),
        metadata,
        ..Card::default()
    }
}

fn title(kind: &str) -> Title {
    let detail = json!({ "content_id": "a", "type": kind, "title": "Title" });
    let mut title = Title::read(detail.to_string().as_bytes(), "https://media.example").unwrap();
    title.ratings = vec![rating("imdb", "IMDb", "8.1")];
    title
}

mod hero {
    use super::*;

    fn a_card(kind: &str, metadata: Option<Metadata>) -> Card {
        Card {
            resolution: Some("2160p".into()),
            audio_channels: Some("5.1".into()),
            ..card(kind, metadata)
        }
    }

    fn scores(additions: &Additions) -> Vec<&str> {
        let ratings = additions.ratings.iter();
        ratings.map(|score| score.text.as_ref()).collect()
    }

    #[test]
    fn the_detail_brings_its_scores_and_credit_and_the_card_keeps_its_facts() {
        let facts = metadata(Some("PG"), &["2024", "2h"], &["Movie", "Drama"]);
        let mut title = title("movie");
        title.facts = texts(&["2023", "1h"]);
        title.content_rating = Some("R".into());
        title.credit_line = Some("Directed by A".into());
        let hero = additions(&a_card("movie", Some(facts)), &title, None);
        assert_eq!(hero.metadata, ["2024 · 2h · PG · Drama"]);
        assert_eq!(scores(&hero), ["8.1"]);
        assert_eq!(hero.details, "Directed by A · 5.1 · 4K");
        assert_eq!(hero.credit, "Directed by A");
        let bare = additions(&a_card("movie", None), &title, None);
        assert_eq!((bare.metadata.len(), bare.ratings.len()), (0, 0));
    }

    #[test]
    fn a_title_without_a_credit_leaves_the_quality() {
        for credit_line in [None, Some("  ".to_owned())] {
            let mut title = title("movie");
            title.credit_line = credit_line;
            let hero = additions(&a_card("movie", None), &title, None);
            assert_eq!((&*hero.details, &*hero.credit), ("5.1 · 4K", ""));
            assert_eq!(additions(&card("movie", None), &title, None).details, "");
        }
    }

    #[test]
    fn an_episode_shows_its_series_credit_and_rating_with_its_own_scores() {
        let mut episode = title("episode");
        episode.compact_episode_facts = Some(texts(&["Jan 5, 2024", "52 min"]));
        episode.content_rating = Some("R".into());
        episode.credit_line = Some("Directed by B".into());
        episode.genres = texts(&["Mystery"]);
        let card = a_card("episode", None);
        let alone = additions(&card, &episode, None);
        assert_eq!(alone.metadata, ["Jan 5, 2024 · 52 min · R · Mystery"]);
        assert_eq!(alone.credit, "Directed by B");

        let mut series = title("series");
        series.content_rating = Some("TV-MA".into());
        series.credit_line = Some("Starring C".into());
        series.genres = texts(&["Comedy", "Crime"]);
        series.ratings = vec![rating("tmdb", "TMDB", "9.9")];
        let hero = additions(&card, &episode, Some(&series));
        let long = "Jan 5, 2024 · 52 min · TV-MA · Comedy · Crime";
        assert_eq!(
            hero.metadata,
            [long, "Jan 5, 2024 · 52 min · TV-MA · Comedy"]
        );
        assert_eq!(scores(&hero), ["8.1"]);
        assert_eq!(hero.details, "Starring C · 5.1 · 4K");
        assert_eq!(hero.credit, "Starring C");
    }
}

mod reader {
    use super::*;

    const TOKENS: [&str; 3] = ["Movie", "Genre A", "Genre B"];

    fn a_card() -> Card {
        Card {
            overview: Some("Card overview.\nSecond paragraph.".into()),
            ..card(
                "movie",
                Some(metadata(Some("PG"), &["2026", "1h 30m"], &TOKENS)),
            )
        }
    }

    fn detail() -> Title {
        let mut title = title("movie");
        title.tagline = Some(" Tagline ".into());
        title.overview = Some("Detail overview.".into());
        title.source_tokens = texts(&TOKENS);
        title.content_rating = Some("PG".into());
        title.facts = texts(&["2026", "1h 30m"]);
        title.ratings = vec![rating("tmdb", "TMDB", "7.5")];
        title
    }

    fn facts(card: &Card, title: &Title) -> String {
        card_reader(card, Some(title)).facts.unwrap()
    }

    // The reader draws no rating boxes, so it names each score's source as plain text ("TMDB 7.5").
    #[test]
    fn it_shows_the_cards_text_and_adds_the_tagline() {
        let reader = card_reader(&a_card(), Some(&detail()));
        let facts = "2026 · 1h 30m · PG · Genre A · Genre B · TMDB 7.5";
        assert_eq!(reader.title, "Title");
        assert_eq!(reader.facts.as_deref(), Some(facts));
        assert_eq!(reader.tagline.as_deref(), Some("Tagline"));
        let synopsis = "Card overview.\nSecond paragraph.";
        assert_eq!(reader.synopsis.as_deref(), Some(synopsis));
    }

    #[test]
    fn a_missing_overview_and_missing_facts_come_from_the_detail() {
        let card = Card {
            overview: Some(" ".into()),
            metadata: None,
            ..a_card()
        };
        let reader = card_reader(&card, Some(&detail()));
        let facts = "2026 · 1h 30m · PG · Genre A · Genre B · TMDB 7.5";
        assert_eq!(reader.facts.as_deref(), Some(facts));
        assert_eq!(reader.synopsis.as_deref(), Some("Detail overview."));
        let nothing = CardReader {
            title: "Title".into(),
            facts: None,
            tagline: None,
            synopsis: None,
        };
        assert_eq!(card_reader(&card, None), nothing);
    }

    #[test]
    fn partial_facts_are_filled_and_none_comes_twice() {
        let mut series = detail();
        series.kind = "series".into();
        series.facts = texts(&["2026", "2 Seasons"]);
        series.source_tokens = texts(&["TV Show", "Genre A", "Genre B"]);
        let with = |metadata| Card {
            kind: "series".into(),
            metadata,
            ..a_card()
        };
        let known = Metadata {
            ratings: Vec::new(),
            ..metadata(None, &["2025"], &["TV Show", "genre a"])
        };
        let partial = "2025 · 2 Seasons · PG · genre a · Genre B · TMDB 7.5";
        assert_eq!(facts(&with(Some(known)), &series), partial);
        let whole = "2026 · 2 Seasons · PG · Genre A · Genre B · TMDB 7.5";
        assert_eq!(facts(&with(None), &series), whole);
    }

    #[test]
    fn a_missing_year_goes_before_the_length_that_is_there() {
        let card = Card {
            metadata: Some(metadata(Some("PG"), &["50 min"], &["Movie"])),
            ..a_card()
        };
        let expected = "2026 · 50 min · PG · Genre A · Genre B · TMDB 7.5";
        assert_eq!(facts(&card, &detail()), expected);
    }

    #[test]
    fn the_details_scores_replace_the_cards() {
        let scored = |ratings| {
            let mut title = detail();
            title.ratings = ratings;
            title
        };
        let line = "2026 · 1h 30m · PG · Genre A · Genre B";
        let critic = scored(vec![rating("rt_critic", "RT", "95%")]);
        assert_eq!(facts(&a_card(), &critic), format!("{line} · RT 95%"));
        assert_eq!(facts(&a_card(), &scored(Vec::new())), line);
    }

    #[test]
    fn an_episode_is_named_by_its_own_title() {
        let mut card = Card {
            kind: "episode".into(),
            title: "Series".into(),
            episode_title: Some("Episode".into()),
            ..a_card()
        };
        let mut detail = title("episode");
        detail.subtitle = Some("Of the detail".into());
        let reader = card_reader(&card, Some(&detail));
        assert_eq!((&*reader.title, reader.tagline), ("Episode", None));
        card.episode_title = Some(" ".into());
        assert_eq!(card_reader(&card, Some(&detail)).title, "Of the detail");
        assert_eq!(card_reader(&card, None).title, "Series");
    }
}
