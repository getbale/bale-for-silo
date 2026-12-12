//! The Detail page's content, platform-neutral: its sections and their focus stops.

use crate::card::Face;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SectionShape {
    #[default]
    Poster,
    Wide,
    Cast,
    /// The Details facts (label and value rows): a block, not a rail.
    Facts,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SectionCard {
    pub id: String,
    pub name: String,
    pub face: Face,
    pub picture: Option<String>,
    /// A cast card's role, under the name.
    pub role: String,
    /// An episode's season: its index among the section's tabs.
    pub season: Option<usize>,
    /// With no `picture`: the series' logo centred over its wide art or poster (ui-components.md "Wide card art").
    pub title_art: Option<TitleArtKeys>,
}

/// The host's keys of a title-art card: the logo, and the background blurred under it (none: the rest fill).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TitleArtKeys {
    pub logo: String,
    pub background: Option<String>,
}

/// A season tab (ui-components B.4 Season tabs): its name, the count shown while it has focus ("8 episodes",
/// "3 left"), and a started season's watched share (0 when new or finished: no shade).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SeasonTab {
    pub name: String,
    pub count: String,
    pub watched: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Section {
    pub title: String,
    /// The count after the title (B.1 "Row headings on Detail"), when the host shows one.
    pub count: Option<String>,
    pub shape: SectionShape,
    pub cards: Vec<SectionCard>,
    /// [`SectionShape::Facts`]: the rows, label and value.
    pub facts: Vec<(String, String)>,
    /// The episodes: their season tabs, shown in place of the heading (empty for other sections).
    pub tabs: Vec<SeasonTab>,
    /// The selected season's tab, while no episode is focused or remembered.
    pub selected: usize,
    /// The card the rail rests on and focus comes back to (the host's remembered or next-up episode).
    pub remember: Option<usize>,
    /// The visible slot the remembered card is put in, once (a season picked: 0); None keeps the rail's scroll.
    pub remember_slot: Option<usize>,
    /// Skeleton cards before the first card and after the last (PM-Series-6: a neighbouring season still loading);
    /// they take no focus.
    pub skeletons: (usize, usize),
}

impl Section {
    /// Its focus stops: the cards, or the facts block as one.
    pub fn stops(&self) -> usize {
        if self.shape == SectionShape::Facts {
            usize::from(!self.facts.is_empty())
        } else {
            self.cards.len()
        }
    }

    /// The cards among `columns` (the realised ones): none for the facts block, whose stop is no card.
    pub fn cards_in(
        &self,
        columns: std::ops::Range<usize>,
    ) -> impl Iterator<Item = (usize, &SectionCard)> {
        columns.filter_map(|c| self.cards.get(c).map(|card| (c, card)))
    }

    /// Stop `stop`'s name for the host: its card's, or the section's heading for the facts block.
    pub fn stop_name(&self, stop: usize) -> &str {
        self.cards.get(stop).map_or(&self.title, |card| &card.name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_section_with_a_stop_but_no_cards_realises_nothing_and_is_named_by_its_heading() {
        let facts = Section {
            title: "Details".into(),
            shape: SectionShape::Facts,
            facts: vec![("Director".into(), "A".into())],
            ..Section::default()
        };
        assert_eq!(facts.stops(), 1);
        assert_eq!(facts.cards_in(0..8).count(), 0);
        assert_eq!(facts.stop_name(0), "Details");
        let empty = Section {
            facts: Vec::new(),
            ..facts.clone()
        };
        assert_eq!(empty.stops(), 0);
        let rail = Section {
            cards: vec![SectionCard {
                name: "Ann".into(),
                ..SectionCard::default()
            }],
            ..Section::default()
        };
        assert_eq!(rail.cards_in(0..8).map(|(c, _)| c).collect::<Vec<_>>(), [0]);
        assert_eq!(rail.stop_name(0), "Ann");
    }
}
