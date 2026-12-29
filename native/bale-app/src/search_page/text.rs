//! What Search says (the copy of TvSearchScreen.kt).

use bale_core::region_formats::Grouping;

use crate::media::Media;

/// How well the number of results is known.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Amount {
    Exact,
    /// The server's guess.
    About,
    /// There are more, which aren't read yet.
    AtLeast,
}

/// The count after the field.
pub fn results(total: u64, amount: Amount, has_people: bool, thousands: &Grouping) -> String {
    let count = thousands.count(total);
    match (total, amount) {
        (0, _) if has_people => "No matching titles".to_owned(),
        (0, _) => "No results".to_owned(),
        (_, Amount::About) => format!("About {count} results"),
        (1, _) => "1 result".to_owned(),
        (_, Amount::AtLeast) => format!("{count}+ results"),
        (_, Amount::Exact) => format!("{count} results"),
    }
}

/// The count of the filter "Request".
pub fn to_request(shown: u64, has_more: bool, thousands: &Grouping) -> String {
    let count = thousands.count(shown);
    match (shown, has_more) {
        (0, _) => "None to request".to_owned(),
        (_, true) => format!("{count}+ to request"),
        (_, false) => format!("{count} to request"),
    }
}

/// The empty field's hint.
pub fn placeholder(offered: &[Media]) -> String {
    format!("Search {}", names(offered))
}

/// What the page says before anything is typed.
pub fn description(offered: &[Media]) -> String {
    format!("Find {} in one place.", names(offered))
}

/// What there is to find, "movies and series".
fn names(offered: &[Media]) -> String {
    let kinds = offered.iter().filter(|media| **media != Media::All);
    let names: Vec<_> = kinds.map(|media| media.label().to_lowercase()).collect();
    match &names[..] {
        [] => "your library".to_owned(),
        [one] => one.clone(),
        [one, two] => format!("{one} and {two}"),
        [before @ .., last] => format!("{}, and {last}", before.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// "1.284".
    fn thousands() -> Grouping {
        Grouping {
            separator: ".".to_owned(),
            ..Grouping::default()
        }
    }

    #[test]
    fn the_count_says_how_well_it_is_known() {
        use Amount::*;
        for (total, amount, has_people, expected) in [
            (0, Exact, true, "No matching titles"),
            (0, About, false, "No results"),
            (1, Exact, false, "1 result"),
            (1, AtLeast, false, "1 result"),
            (1, About, false, "About 1 results"),
            (40, AtLeast, false, "40+ results"),
            (42, About, true, "About 42 results"),
            (42, Exact, false, "42 results"),
            (1_284, Exact, false, "1.284 results"),
            (1_284, About, false, "About 1.284 results"),
            (1_240, AtLeast, false, "1.240+ results"),
        ] {
            assert_eq!(results(total, amount, has_people, &thousands()), expected);
        }
    }

    #[test]
    fn the_titles_to_request_are_counted() {
        for (shown, has_more, expected) in [
            (0, false, "None to request"),
            (1, false, "1 to request"),
            (16, false, "16 to request"),
            (40, true, "40+ to request"),
            (1_016, false, "1.016 to request"),
            (1_040, true, "1.040+ to request"),
        ] {
            assert_eq!(to_request(shown, has_more, &thousands()), expected);
        }
    }

    #[test]
    fn the_libraries_are_named() {
        use Media::*;
        assert_eq!(placeholder(&[All]), "Search your library");
        assert_eq!(placeholder(&[All, Audiobooks]), "Search audiobooks");
        assert_eq!(
            placeholder(&[All, Movies, Series]),
            "Search movies and series"
        );
        assert_eq!(
            description(&[All, Movies, Series, Audiobooks]),
            "Find movies, series, and audiobooks in one place."
        );
    }
}
