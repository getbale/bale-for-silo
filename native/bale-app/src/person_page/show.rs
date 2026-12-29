//! What a person's page looks like.

use bale_core::grid_calls::Profile;
use ui::grid_content::{Control, Header, More, Person, State};
use unicode_segmentation::UnicodeSegmentation;

use super::PersonPage;
use crate::card_grid::Draw;
use crate::host::Request;
use crate::media::Media;

const NO_PERSON: &str = "Couldn't load this person.";
const NO_TITLES: &str = "Couldn't load works. Try again.";

impl PersonPage {
    /// Draws the titles the drawn page doesn't have yet, all of them without `append`, and what is known around them.
    pub(super) fn show(&mut self, append: bool) {
        if !append {
            self.grid.drawn = 0;
        }
        let (count, has_failed) = (self.titles.count(), self.titles.failed().is_some());
        let is_loaded = self.titles.is_loaded();
        if is_loaded && (self.total > 0 || !self.titles.has_more()) {
            let known = if self.total > 0 {
                self.total
            } else {
                count as i64
            };
            self.counts.insert(self.chosen, known);
        }
        self.show_person();
        self.show_header();
        if count == 0 && has_failed {
            self.draw(Draw::Action(None));
            self.draw(Draw::State(State::Error {
                message: NO_TITLES.to_owned(),
            }));
            return;
        }
        if count > self.grid.drawn || self.grid.drawn == 0 {
            self.show_cards();
        }
        if count == 0 && is_loaded {
            self.draw(Draw::Action(None));
            self.draw(Draw::State(State::Empty {
                heading: "No titles found".to_owned(),
                hint: "There are no movies or series linked to this person yet.".to_owned(),
            }));
        } else {
            self.draw(Draw::State(State::Content));
        }
        self.draw(Draw::More(match has_failed {
            true => More::Failed,
            false if self.titles.is_loading() => More::Loading,
            false => More::Idle,
        }));
    }

    pub(super) fn show_cards(&mut self) {
        let (cards, names) = self.grid.draw_new(&self.titles, Some(self.total));
        self.draw(cards);
        self.ask(names);
    }

    /// The page's name for a screen reader.
    pub(super) fn tell_title(&mut self) {
        let name = self.profile.as_ref().map(|person| person.name.clone());
        let title = name.unwrap_or_else(|| "Person".to_owned());
        self.ask(Request::Page { title });
    }

    /// The info box; an empty one until the person is read.
    pub(super) fn show_person(&mut self) {
        let person = self.profile.as_ref().map(|person| Person {
            name: person.name.clone(),
            initials: initials(&person.name),
            photo: person.photo.as_ref().map(|photo| photo.key().to_owned()),
            birth: facts(person),
            bio: person.bio.clone().unwrap_or_default(),
            details: self.count(Media::All).map_or(String::new(), |all| {
                let titles = self.thousands.counted(all, "title", "titles");
                format!("{titles} in your library")
            }),
        });
        self.draw(Draw::Person(person.unwrap_or_default()));
    }

    /// In place of the person: the message with Retry, and no pills, which would have nothing to choose from.
    pub(super) fn show_unreadable(&mut self) {
        self.is_unreadable = true;
        self.show_header();
        self.draw(Draw::State(State::Error {
            message: NO_PERSON.to_owned(),
        }));
    }

    /// The pills, each with its count once that is known.
    pub(super) fn show_header(&mut self) {
        if self.is_unreadable {
            self.draw(Draw::Header(Header::default()));
            return;
        }
        let controls = self.offered.iter().map(|&media| {
            let label = media.label();
            let label = match self.count(media) {
                Some(count) => format!("{label} {}", self.thousands.count(count)),
                None => label.to_owned(),
            };
            Control {
                active: media == self.chosen,
                name: label.clone(),
                label,
                ..Control::default()
            }
        });
        let controls = controls.collect();
        self.draw(Draw::Header(Header {
            controls,
            ..Header::default()
        }));
    }

    fn count(&self, media: Media) -> Option<u64> {
        let count = self.counts.get(&media)?;
        u64::try_from(*count).ok()
    }
}

/// Born, died or age, and the birthplace, on one line.
pub fn facts(person: &Profile) -> String {
    person.metadata.join(" · ")
}

/// The first letter of the first two words, in capitals.
fn initials(name: &str) -> String {
    let words = name.split(' ').filter(|word| !word.is_empty()).take(2);
    let letters = words.filter_map(|word| word.graphemes(true).next());
    letters.map(str::to_uppercase).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initials_are_of_at_most_two_words() {
        for (name, expected) in [
            (" a person third ", "AP"),
            ("single", "S"),
            ("", ""),
            ("émile zola", "ÉZ"),
        ] {
            assert_eq!(initials(name), expected, "{name}");
        }
    }
}
