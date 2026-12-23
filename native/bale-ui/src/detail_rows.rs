//! The title page's sections laid out, platform-neutral: their visible slots, where their cards start, and what the
//! focus model ([`crate::detail`]) knows of each.

use crate::detail::Section as ModelSection;
use crate::detail_page::{Section, SectionShape};
use crate::layout::{Layout, Slots};

/// The slots of a shape's cards.
pub fn slots(layout: &Layout, shape: SectionShape) -> &Slots {
    match shape {
        SectionShape::Poster | SectionShape::Facts => &layout.poster,
        SectionShape::Wide => &layout.wide,
        SectionShape::Cast => &layout.cast,
    }
}

/// From a section's top to its cards: the heading and the gap M, or the season tabs and the gap M (tokens
/// `rows.episodes`).
pub fn art_top(layout: &Layout, section: &Section) -> f32 {
    if section.has_heading() {
        layout.heading_to_art
    } else {
        tab_height(layout) + layout.gap_m
    }
}

/// A rail's height from its top to the end of its captions (cast: the role line too). A season without episodes, or with
/// none here yet, is as high as one with them.
pub fn rail_height(layout: &Layout, section: &Section) -> f32 {
    let row = layout.row_height(slots(layout, section.shape));
    if section.shape == SectionShape::Cast {
        row + layout.caption.line
    } else {
        row - layout.heading_to_art + art_top(layout, section)
    }
}

/// Where card `column` of a row starts while the row isn't scrolled.
pub fn card_left(slots: &Slots, column: f32) -> f32 {
    slots.left + column * slots.pitch
}

/// Tokens `tab_height`: 14u.
pub fn tab_height(layout: &Layout) -> f32 {
    let unit = layout.platform.height / 270.0;
    (14.0 * unit / layout.platform.step + 0.001).floor() * layout.platform.step
}

/// A section as the focus model sees it; `height` from its heading to the end of its captions, or of its last fact.
pub fn model_section(layout: &Layout, section: &Section, height: f32) -> ModelSection {
    let facts = section.shape == SectionShape::Facts;
    let season = |card: &crate::detail_page::SectionCard| card.season.unwrap_or(section.selected);
    ModelSection {
        kind: section.kind.clone(),
        slots: if facts {
            1
        } else {
            slots(layout, section.shape).count
        },
        count: section.stops(),
        height,
        gap: layout.gap_l,
        block: facts,
        tabs: section.tabs.len(),
        selected: section.selected,
        seasons: section.cards.iter().map(season).collect(),
        awaited: section.awaited,
        empty: section.empty.is_some(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detail_page::{SeasonTab, SectionCard};
    use crate::layout::XBOX;

    #[test]
    fn the_cards_start_under_the_heading_or_under_the_season_tabs() {
        let layout = Layout::new(XBOX);
        let mut section = Section::default();
        assert_eq!(art_top(&layout, &section), layout.heading_to_art);
        section.tabs = vec![SeasonTab::default()];
        assert_eq!(tab_height(&layout), 28.0);
        assert_eq!(art_top(&layout, &section), 28.0 + layout.gap_m);
        // Before the seasons are known, too.
        let awaited = Section {
            awaited: true,
            ..Section::default()
        };
        assert_eq!(art_top(&layout, &awaited), art_top(&layout, &section));
    }

    #[test]
    fn a_season_is_as_high_without_episodes_as_with_them() {
        let layout = Layout::new(XBOX);
        let season = |cards: usize, empty: Option<&str>| Section {
            shape: SectionShape::Wide,
            tabs: vec![SeasonTab::default()],
            cards: vec![SectionCard::default(); cards],
            empty: empty.map(str::to_owned),
            ..Section::default()
        };
        let full = rail_height(&layout, &season(9, None));
        assert_eq!(rail_height(&layout, &season(0, Some("No episodes"))), full);
        assert_eq!(rail_height(&layout, &season(0, None)), full);
        let awaited = Section {
            shape: SectionShape::Wide,
            awaited: true,
            ..Section::default()
        };
        assert_eq!(rail_height(&layout, &awaited), full);
        // The other rows are a landing's, the cast a role line higher.
        let row = |shape| Section {
            shape,
            ..Section::default()
        };
        let posters = rail_height(&layout, &row(SectionShape::Poster));
        assert_eq!(posters, layout.row_height(&layout.poster));
        let cast = rail_height(&layout, &row(SectionShape::Cast));
        assert_eq!(cast, layout.row_height(&layout.cast) + layout.caption.line);
    }

    #[test]
    fn the_model_gets_a_row_of_cards_with_their_seasons() {
        let layout = Layout::new(XBOX);
        let card = |season| SectionCard {
            season,
            ..SectionCard::default()
        };
        let episodes = Section {
            kind: Some("episodes".into()),
            shape: SectionShape::Wide,
            // A card without a season is in the selected one.
            cards: vec![card(Some(0)), card(Some(2)), card(None)],
            tabs: vec![SeasonTab::default(); 3],
            selected: 1,
            ..Section::default()
        };
        let model = model_section(&layout, &episodes, 180.0);
        assert_eq!(model.kind.as_deref(), Some("episodes"));
        assert_eq!((model.slots, model.count, model.height), (4, 3, 180.0));
        assert_eq!((model.tabs, model.selected, model.block), (3, 1, false));
        assert_eq!(model.seasons, [0, 2, 1]);
    }

    #[test]
    fn the_model_gets_episodes_still_to_come_as_a_row_without_stops() {
        let layout = Layout::new(XBOX);
        let awaited = Section {
            shape: SectionShape::Wide,
            awaited: true,
            ..Section::default()
        };
        let model = model_section(&layout, &awaited, 180.0);
        assert_eq!((model.count, model.tabs, model.awaited), (0, 0, true));
    }

    #[test]
    fn the_model_gets_the_facts_as_one_stop_that_scrolls_the_page() {
        let layout = Layout::new(XBOX);
        let facts = Section {
            shape: SectionShape::Facts,
            facts: vec![
                ("Director".into(), "A".into()),
                ("Studio".into(), "B".into()),
            ],
            ..Section::default()
        };
        let model = model_section(&layout, &facts, 150.0);
        assert_eq!((model.slots, model.count, model.block), (1, 1, true));
    }
}
