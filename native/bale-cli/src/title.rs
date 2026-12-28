//! `bale-cli detail` and `progress`: one title as its page has it.

use std::io::Write;

use bale_core::catalog::episodes::{Episode, Season};
use bale_core::catalog::play_episode::PlayEpisode;
use bale_core::catalog::title::Title;
use bale_core::catalog::title::trailers::{Trailer, TrailerLaunch};
use bale_core::catalog::title_json::actions;
use bale_core::title_calls::TitleArguments;
use bale_core::title_calls::{self, CollectionsArguments, EpisodesArguments, SeasonsArguments};
use bale_core::title_choice::Viewer;

use crate::failure::Done;
use crate::session::Session;

pub fn read(session: &Session, id: &str, library: Option<&str>) -> Done<Title> {
    let arguments = TitleArguments::for_page(id.to_owned(), library.map(str::to_owned));
    Ok(session.ask(|api| title_calls::title(api, &arguments))?)
}

/// Only reads: where a profile stopped, as the title's page gets it.
pub fn progress(session: &Session, id: &str, profile: &str, out: &mut impl Write) -> Done {
    session.act_as(profile)?;
    let title = read(session, id, None)?;
    let seconds = |value: Option<f64>| value.map(|value| value.to_string()).unwrap_or_default();
    writeln!(
        out,
        "{} resume={} position={} {} play={}",
        title.title,
        seconds(title.resume_seconds),
        seconds(title.playback_position_seconds),
        flags(&title),
        title.play_target_id
    )?;
    Ok(())
}

fn flags(title: &Title) -> String {
    let flags = title.flags;
    format!(
        "watchlist={} favorite={} watched={}",
        flags.in_watchlist, flags.is_favorite, flags.played
    )
}

pub fn detail(session: &Session, id: &str, library: Option<&str>, out: &mut impl Write) -> Done {
    let title = read(session, id, library)?;
    page(&title, out)?;
    if title.is_series() {
        episodes(session, &title, library, out)?;
    } else {
        writeln!(out, "  buttons: {}", buttons(&title, None))?;
    }
    for trailer in &title.trailers {
        let secondary = trailer.secondary.as_deref().unwrap_or_default();
        let does = does(trailer);
        writeln!(out, "  trailer: {} ({secondary}): {does}", trailer.title)?;
    }
    writeln!(out, "  collections: {}", collections(session, &title))?;
    Ok(())
}

/// Its hero, its cast and its files.
fn page(title: &Title, out: &mut impl Write) -> Done {
    let or_empty = |text: &Option<String>| text.clone().unwrap_or_default();
    let subtitle = title.subtitle.as_ref().map(|text| format!(" — {text}"));
    let subtitle = subtitle.unwrap_or_default();
    writeln!(out, "{}{subtitle}  [{}]", title.title, title.kind)?;
    let kinds = title.source_tokens.join(" · ");
    writeln!(out, "  {kinds}  {}", or_empty(&title.content_rating))?;
    let ratings = title.ratings.iter();
    let ratings: Vec<_> = ratings
        .map(|rating| format!("{} {}", rating.name, rating.display))
        .collect();
    let (facts, badges) = (title.facts.join(" · "), title.quality_badges.join(" "));
    writeln!(out, "  {facts}  {}  {badges}", ratings.join(" "))?;
    writeln!(out, "  {}", or_empty(&title.tagline))?;
    writeln!(out, "  {}", or_empty(&title.credit_line))?;
    let season = title
        .play_season_number
        .map(|season| format!(" (season {season})"));
    let (play, season) = (&title.play_target_id, season.unwrap_or_default());
    writeln!(out, "  {}  play: {play}{season}", flags(title))?;
    let cast = title.cast.iter().take(5);
    let cast: Vec<_> = cast
        .map(|member| format!("{} ({})", member.name, or_empty(&member.role)))
        .collect();
    writeln!(out, "  cast: {}", cast.join(", "))?;
    for line in title.listing() {
        writeln!(out, "{line}")?;
    }
    Ok(())
}

fn episodes(session: &Session, title: &Title, library: Option<&str>, out: &mut impl Write) -> Done {
    let library_id = library.map(str::to_owned);
    let series_id = title.content_id.clone();
    let arguments = SeasonsArguments {
        series_id: series_id.clone(),
        library_id: library_id.clone(),
    };
    let seasons = session.ask(|api| title_calls::seasons(api, &arguments))?;
    let named = seasons
        .iter()
        .map(|season| format!("{} ({})", season.title, season.episode_count));
    writeln!(out, "  seasons: {}", named.collect::<Vec<_>>().join(", "))?;
    let first = seasons.first().map(|season: &Season| season.number);
    let arguments = EpisodesArguments {
        series_id,
        season: title.play_season_number.or(first).unwrap_or(1),
        season_id: None,
        library_id,
    };
    let episodes = session.ask(|api| title_calls::episodes(api, &arguments))?;
    let next = episodes
        .iter()
        .find(|episode| episode.content_id == title.play_target_id);
    writeln!(out, "  buttons: {}", buttons(title, next))?;
    for episode in episodes.iter().take(3) {
        let (caption, facts) = (episode.rail_caption(), episode.facts().join(" · "));
        let watched = if episode.played { " (watched)" } else { "" };
        writeln!(out, "    {caption}  ({facts}){watched}")?;
    }
    Ok(())
}

/// Under its hero: "Resume S01E02 (12 min left), Start Over, Trailer, …".
fn buttons(title: &Title, episode: Option<&Episode>) -> String {
    // An edition that wasn't played yet starts at its beginning.
    let is_same_clock = !title.launch(Viewer::default(), None).starts_over;
    let actions = actions(title, episode.map(PlayEpisode::Row), is_same_clock);
    let labels = actions.into_iter().map(|action| match action.detail {
        Some(detail) => format!("{} ({detail})", action.label),
        None => action.label,
    });
    labels.collect::<Vec<_>>().join(", ")
}

/// What choosing its card does, never its link.
fn does(trailer: &Trailer) -> String {
    match trailer.source.launch() {
        Some(TrailerLaunch::Extra {
            content_id,
            file_id,
        }) => {
            let file = file_id.map(|file| format!(" file={file}"));
            format!("plays extra {content_id}{}", file.unwrap_or_default())
        }
        Some(TrailerLaunch::Link(_)) => "opens YouTube".to_owned(),
        None => "does nothing".to_owned(),
    }
}

/// One collection's other titles, or the collections that hold it.
fn collections(session: &Session, title: &Title) -> String {
    let arguments = CollectionsArguments {
        id: title.content_id.clone(),
        kind: title.kind.clone(),
    };
    match session.ask(|api| title_calls::collections(api, &arguments)) {
        Ok(Some((row, page))) => {
            let preview = match row.collection {
                Some(_) => " (preview + Explore all)",
                None => "",
            };
            let cards = page.cards();
            let cards = cards.map(|card| format!("{} [{}]", card.title, card.content_id));
            let cards: Vec<_> = cards.collect();
            format!("{}{preview}: {}", row.title, cards.join(", "))
        }
        Ok(None) => "none".to_owned(),
        // The page goes without it too.
        Err(_) => "read failed".to_owned(),
    }
}
