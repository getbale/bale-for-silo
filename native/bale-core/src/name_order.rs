//! The order of names in the viewer's language, as `StringComparer.CurrentCulture` has it: Windows knows the languages.

use std::cmp::Ordering;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Case {
    Counts,
    Ignored,
}

#[cfg(windows)]
pub fn compare_names(a: &str, b: &str, case: Case) -> Ordering {
    use windows::Win32::Globalization::{
        CSTR_EQUAL, CSTR_GREATER_THAN, CSTR_LESS_THAN, CompareStringEx, LINGUISTIC_IGNORECASE,
        SORT_STRINGSORT,
    };
    use windows_core::PCWSTR;

    // Hyphens and apostrophes come before the letters, as in .NET.
    let flags = match case {
        Case::Counts => SORT_STRINGSORT,
        Case::Ignored => SORT_STRINGSORT | LINGUISTIC_IGNORECASE,
    };
    let wide = |text: &str| text.encode_utf16().collect::<Vec<u16>>();
    let (wide_a, wide_b) = (wide(a), wide(b));
    // No name of a language means the viewer's.
    let language = PCWSTR::null();
    // SAFETY: both texts live through the call, which gets their lengths; the parameters that must be null are.
    let order = unsafe { CompareStringEx(language, flags, &wide_a, &wide_b, None, None, None) };
    match order {
        CSTR_LESS_THAN => Ordering::Less,
        CSTR_EQUAL => Ordering::Equal,
        CSTR_GREATER_THAN => Ordering::Greater,
        // A text too long for Windows.
        _ => a.cmp(b),
    }
}

/// Good enough for the tests, whose names are plain.
#[cfg(not(windows))]
pub fn compare_names(a: &str, b: &str, case: Case) -> Ordering {
    let folded = a.to_lowercase().cmp(&b.to_lowercase());
    match case {
        Case::Counts => folded.then_with(|| b.cmp(a)),
        Case::Ignored => folded,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_in_the_order_of_a_language_not_of_their_bytes() {
        let sorted = |case: Case| {
            let mut names = ["Zebra", "apple", "Apple", "banana"];
            names.sort_by(|a, b| compare_names(a, b, case));
            names
        };
        assert_eq!(sorted(Case::Counts), ["apple", "Apple", "banana", "Zebra"]);
        assert_eq!(sorted(Case::Ignored), ["apple", "Apple", "banana", "Zebra"]);
        assert_eq!(compare_names("a", "A", Case::Ignored), Ordering::Equal);
        assert_ne!(compare_names("a", "A", Case::Counts), Ordering::Equal);
    }
}
