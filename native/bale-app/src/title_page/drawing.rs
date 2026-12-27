//! bale-core's drawing of a title's page as native/bale-ui draws it.

use bale_core::catalog::title_json::{
    self, Action, GapFace, Place, SectionKind, TitleArt, TitleJson,
};
use bale_core::title_page::Loading;
use ui::card::{Face, Mark};
use ui::card_art::CardArt;
use ui::detail_content::Page;
use ui::detail_loading::LoadingShape;
use ui::detail_page::{
    ActionItem, ActionKind, GapWords, SeasonTab, Section, SectionCard, SectionShape,
};
use ui::detail_place::FocusPlace;

use crate::cards::style;
use crate::detail_cards::Draw;
use crate::landing_cards::{drawn_art, drawn_face, drawn_hero};

/// The whole page.
pub fn page(drawing: TitleJson) -> Draw {
    Draw::Page {
        focus: drawing.focus.map(|place| match place {
            Place::Card { section, column } => FocusPlace::Card { section, column },
            Place::Action { action } => FocusPlace::Action(action),
        }),
        page: Box::new(Page {
            hero: drawn_hero(drawing.hero),
            actions: drawing.actions.into_iter().map(button).collect(),
            sections: drawing.sections.into_iter().map(section).collect(),
            badges: drawing.badge_style.as_ref().map(style),
        }),
    }
}

/// The hero and the buttons.
pub fn top(drawing: TitleJson) -> Draw {
    Draw::Top {
        // A card's place would be one among sections that aren't in this drawing.
        focus: match drawing.focus {
            Some(Place::Action { action }) => Some(action),
            Some(Place::Card { .. }) | None => None,
        },
        hero: Box::new(drawn_hero(drawing.hero)),
        actions: drawing.actions.into_iter().map(button).collect(),
    }
}

pub fn shape(loading: Loading) -> LoadingShape {
    match loading {
        Loading::Series => LoadingShape::Series,
        Loading::Movie => LoadingShape::Movie,
        Loading::None => LoadingShape::Nothing,
    }
}

/// The name of a row, by which the drawn page's events name it.
pub fn row_name(kind: SectionKind) -> &'static str {
    match kind {
        SectionKind::Episodes => "episodes",
        SectionKind::Cast => "cast",
        SectionKind::Trailers => "trailers",
        SectionKind::Collections => "collections",
        SectionKind::Related => "related",
        SectionKind::Details => "details",
    }
}

pub fn row_named(name: &str) -> Option<SectionKind> {
    const ROWS: [SectionKind; 6] = [
        SectionKind::Episodes,
        SectionKind::Cast,
        SectionKind::Trailers,
        SectionKind::Collections,
        SectionKind::Related,
        SectionKind::Details,
    ];
    ROWS.into_iter().find(|row| row_name(*row) == name)
}

fn button(action: Action) -> ActionItem {
    ActionItem {
        kind: match action.kind {
            "restart" => ActionKind::Restart,
            "trailer" => ActionKind::Trailer,
            "watchlist" => ActionKind::Watchlist { on: action.on },
            "more" => ActionKind::More,
            "coming-soon" => ActionKind::ComingSoon,
            _ => ActionKind::Play,
        },
        label: action.label,
        detail: action.detail,
        progress: action.progress.map(|share| share as f32),
    }
}

fn section(section: title_json::Section) -> Section {
    let has_play_sign = section.play_sign;
    let cards = section.cards.into_iter();
    let facts = section.facts.unwrap_or_default().iter();
    let mut drawn = Section {
        kind: Some(row_name(section.kind).to_owned()),
        title: section.title.to_owned(),
        count: section.count,
        shape: match section.shape {
            "wide" => SectionShape::Wide,
            "cast" => SectionShape::Cast,
            "facts" => SectionShape::Facts,
            _ => SectionShape::Poster,
        },
        cards: cards.map(|of| card(of, has_play_sign)).collect(),
        facts: facts
            .map(|fact| (fact.label.to_owned(), fact.value.clone()))
            .collect(),
        tabs: section.tabs.iter().map(tab).collect(),
        selected: section.selected.unwrap_or(0),
        remember: section.remember,
        remember_slot: section.remember_slot,
        skeletons: (section.skeletons_before, section.skeletons_after),
        awaited: false,
        empty: None,
    };
    // Once it has anything of its own to show, `loading` says nothing more.
    if section.loading && !drawn.shown() && !drawn.has_placeholders() {
        (drawn.awaited, drawn.shape) = (true, SectionShape::Wide);
    }
    // The text of a season without episodes stands where its cards and any skeleton cards would.
    if let Some(empty) = section.empty
        && drawn.cards.is_empty()
        && !drawn.tabs.is_empty()
    {
        drawn.empty = Some(empty.to_owned());
        drawn.skeletons = (0, 0);
    }
    drawn
}

fn tab(of: &title_json::SeasonTab) -> SeasonTab {
    SeasonTab {
        name: of.tab.name.clone(),
        number: Some(of.number),
        count: of.tab.count.clone(),
        accessible_count: of.tab.accessible_count.clone(),
        watched: of.tab.watched as f32,
    }
}

fn card(card: title_json::SectionCard, has_play_sign: bool) -> SectionCard {
    // The check is an episode's; a poster has a corner of its own for it (ui-components.md "Watched mark").
    let is_watched_episode = card.season.is_some() && card.face.watched;
    let mark = if has_play_sign {
        Some(Mark::Play)
    } else {
        is_watched_episode.then_some(Mark::Watched)
    };
    let art = match (card.face.picture, &card.gap) {
        (Some(_), _) => drawn_art(card.face.picture),
        (None, Some(gap)) => gap_art(gap),
        (None, None) => card.title_art.map_or(CardArt::None, title_art),
    };
    let name = match &card.gap {
        // Its words are drawn, not in its caption.
        Some(gap) => gap.spoken.clone(),
        None => card.face.name.clone().into_owned(),
    };
    SectionCard {
        id: card.face.id.clone().into_owned(),
        name,
        art,
        role: card.role.unwrap_or_default().to_owned(),
        season: card.season,
        explore: card.explore,
        gap: card.gap.map(|gap| GapWords {
            heading: gap.heading,
            date: gap.date,
            opens: gap.opens,
        }),
        face: Face {
            mark,
            ..drawn_face(card.face)
        },
    }
}

/// The series' logo over its background; without a logo the background alone.
fn title_art(art: TitleArt) -> CardArt {
    CardArt::Title {
        logo: Some(art.logo.to_owned()).filter(|logo| !logo.is_empty()),
        background: art.background.map(str::to_owned),
    }
}

fn gap_art(gap: &GapFace) -> CardArt {
    let Some(key) = gap.still.or(gap.background) else {
        return CardArt::None;
    };
    CardArt::Gap {
        key: key.to_owned(),
        is_still: gap.still.is_some(),
        is_gray: gap.missing,
    }
}

#[cfg(test)]
mod tests;
