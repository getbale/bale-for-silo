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
