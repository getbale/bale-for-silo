//! `bale-cli home`, `search` and `overlays`.

use std::io::Write;

use bale_core::artwork_settings::ArtworkSettings;
use bale_core::catalog::grid_list::Ask;
use bale_core::catalog::landing::Landing;
use bale_core::catalog::rows::Row;
use bale_core::grid_calls::{self, Cards, Source};
use bale_core::landing_calls::{self, ForYouArguments, HomeArguments};
use bale_core::page_calls::Widths;
use bale_core::settings_calls::{CardOverlayArguments, card_overlays};
use serde_json::{Value, json};

use crate::failure::{Done, Failure};
use crate::session::Session;

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct HomeOptions {
    json: bool,
    for_you: bool,
}

impl HomeOptions {
    pub fn read(words: &[&str]) -> Done<Self> {
        let mut options = Self::default();
        for word in words {
            match *word {
                "--json" => options.json = true,
                "--for-you" => options.for_you = true,
                _ => return Err(Failure::Usage),
            }
        }
        Ok(options)
    }
}

pub fn home(session: &Session, options: HomeOptions, out: &mut impl Write) -> Done {
    let memory = &session.api.memory;
    let answer = if options.for_you {
        let arguments = ForYouArguments {
            widths: Widths::TV,
            shown: None,
        };
        session.ask(|api| landing_calls::for_you(api, &arguments))?
    } else {
        let arguments = HomeArguments {
            widths: Widths::TV,
            known: ArtworkSettings::default(),
            shown: None,
        };
        let (contract, limit) = (&memory.settings_contract, &memory.item_limit);
        session.ask(|api| landing_calls::home(api, contract, limit, &arguments))?
    };
    let page = answer.page.unwrap_or(Landing::of_rows(Vec::new()));
    match options.json {
        true => as_json(&page.rows, out),
        false => as_text(&page.rows, out),
    }
}

/// All that Bale keeps of each row and card.
fn as_json(rows: &[Row], out: &mut impl Write) -> Done {
    let cards = |row: &Row| {
        row.cards
            .iter()
            .map(|card| card.facts())
            .collect::<Vec<_>>()
    };
    let rows = rows
        .iter()
        .map(|row| json!({ "row": row.facts(), "cards": cards(row) }));
    let rows: Value = rows.collect();
    Ok(writeln!(out, "{rows:#}")?)
}

fn as_text(rows: &[Row], out: &mut impl Write) -> Done {
    for row in rows {
        let shape = if row.wide { "landscape" } else { "poster" };
        let featured = if row.featured { ", featured" } else { "" };
        let (title, kind, count) = (&row.title, &row.section_type, row.cards.len());
        writeln!(
            out,
            "## {title}  ({kind}, {shape}{featured}, {count} cards)"
        )?;
        for card in row.cards.iter().take(5) {
            let episode = card.episode_title.as_ref();
            let episode = episode.map(|title| format!(" — {title}"));
            let progress = card.progress.map(|share| format!(" {:.0}%", share * 100.0));
            let (episode, progress) = (episode.unwrap_or_default(), progress.unwrap_or_default());
            writeln!(out, "   {}{episode}{progress}", card.title)?;
        }
    }
    Ok(())
}

pub fn search(session: &Session, query: &str, out: &mut impl Write) -> Done {
    let cards = Cards::Titles {
        source: Source::Search {
            query: query.trim().to_owned(),
            media_type: None,
            show_audiobooks: true,
        },
        widths: Widths::TV,
    };
    let first = Ask {
        generation: 0,
        after: None,
        shown: None,
        append: false,
    };
    let found = session.ask(|api| grid_calls::read(api, &cards, &first))?;
    for card in found.page.iter().flat_map(Landing::cards) {
        writeln!(out, "{} [{} {}]", card.title, card.kind, card.content_id)?;
        let image = card.image.as_ref().map(|image| image.url());
        writeln!(out, "  image: {}", image.unwrap_or("(none)"))?;
    }
    Ok(())
}

/// The profile's own document, else the server's.
pub fn overlays(session: &Session, out: &mut impl Write) -> Done {
    let arguments = CardOverlayArguments {
        has_profile: session.profile_id().is_some(),
    };
    let overlays = session.ask(|api| card_overlays(api, &arguments))?;
    writeln!(
        out,
        "enabled={} source={} preset={} images={}",
        overlays.enabled,
        overlays.source,
        json!(overlays.preset).as_str().unwrap_or_default(),
        overlays.images.len()
    )?;
    if let Some(style) = &overlays.style {
        writeln!(out, "style: {}", json!(style))?;
    }
    let document = overlays.source_document.as_deref();
    Ok(writeln!(out, "{}", document.unwrap_or("(no document)"))?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_has_two_options() {
        let read = |words: &[&str]| HomeOptions::read(words);
        assert_eq!(read(&[]).unwrap(), HomeOptions::default());
        let both = read(&["--for-you", "--json"]).unwrap();
        assert!(both.json && both.for_you);
        assert!(matches!(read(&["--jsn"]), Err(Failure::Usage)));
    }
}
