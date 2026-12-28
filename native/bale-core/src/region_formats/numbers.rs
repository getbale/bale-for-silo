//! Counts that can run large, with the thousands separator of the viewer's region (Android's LocaleFormat.groupedCount).
//! Years, codes and episode numbers stay ungrouped.

use super::{Languages, Locale, OwnText, Text};

/// The text between two groups of digits, and the sizes of the groups from the right. The last size repeats; 0 ends the
/// grouping.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grouping {
    pub separator: String,
    pub sizes: Vec<usize>,
}

impl Default for Grouping {
    fn default() -> Self {
        Self {
            separator: ",".to_owned(),
            sizes: vec![3],
        }
    }
}

impl Grouping {
    pub fn count(&self, value: u64) -> String {
        let digits = value.to_string();
        let mut rest = digits.as_str();
        let mut groups = Vec::new();
        let mut sizes = self.sizes.iter().copied();
        let mut size = sizes.next().unwrap_or(0);
        while size > 0 && rest.len() > size {
            let (before, group) = rest.split_at(rest.len() - size);
            groups.push(group);
            rest = before;
            size = sizes.next().unwrap_or(size);
        }
        groups.push(rest);
        groups.reverse();
        groups.join(&self.separator)
    }

    /// "1 item", "1,284 items".
    pub fn counted(&self, value: u64, one: &str, many: &str) -> String {
        match value {
            1 => format!("1 {one}"),
            _ => format!("{} {many}", self.count(value)),
        }
    }
}

pub fn grouping(languages: &dyn Languages, locale: &Locale) -> Grouping {
    let name = &locale.name;
    if name.is_empty() {
        return Grouping::default();
    }
    if locale.is_own {
        let own = |text| languages.own_text(name, text).unwrap_or_default();
        return Grouping {
            separator: own(OwnText::ThousandsSeparator),
            sizes: windows_sizes(&own(OwnText::GroupSizes)),
        };
    }
    let separator = languages.text(name, Text::ThousandsSeparator);
    let sizes = languages.group_sizes(name).unwrap_or_default();
    let size = |size: i32| usize::try_from(size).unwrap_or_default();
    Grouping {
        separator: separator.unwrap_or_default(),
        sizes: match sizes {
            (last, 0) => vec![size(last)],
            (last, before) => vec![size(last), size(before)],
        },
    }
}

/// Windows writes "3;2;0", where the 0 means that the size before it repeats. Without it nothing more is grouped.
fn windows_sizes(text: &str) -> Vec<usize> {
    const USUAL: usize = 3;
    if text.is_empty() {
        return vec![USUAL];
    }
    if text.starts_with('0') {
        return vec![0];
    }
    let sizes = text.split(';').map(|size| match size.as_bytes() {
        [digit @ b'0'..=b'9'] => Some(usize::from(digit - b'0')),
        _ => None,
    });
    let Some(mut sizes) = sizes.collect::<Option<Vec<_>>>() else {
        return vec![USUAL];
    };
    // A 0 has nothing after it.
    match sizes.iter().position(|size| *size == 0) {
        Some(at) if at + 1 == sizes.len() => _ = sizes.pop(),
        Some(_) => return vec![USUAL],
        None => sizes.push(0),
    }
    sizes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digits_are_grouped_as_the_language_does() {
        let grouping = |separator: &str, sizes: &[usize]| Grouping {
            separator: separator.to_owned(),
            sizes: sizes.to_vec(),
        };
        let english = Grouping::default();
        assert_eq!(english.count(0), "0");
        assert_eq!(english.count(999), "999");
        assert_eq!(english.count(1_284), "1,284");
        assert_eq!(english.count(12_345_678), "12,345,678");
        assert_eq!(grouping(".", &[3]).count(5_305), "5.305");
        assert_eq!(grouping(",", &[3, 2]).count(12_345_678), "1,23,45,678");
        assert_eq!(grouping(",", &[3, 0]).count(12_345_678), "12345,678");
        assert_eq!(grouping(",", &[]).count(5_305), "5305");
    }

    #[test]
    fn one_is_singular() {
        let english = Grouping::default();
        assert_eq!(english.counted(1, "item", "items"), "1 item");
        assert_eq!(english.counted(0, "item", "items"), "0 items");
        assert_eq!(english.counted(1_284, "item", "items"), "1,284 items");
    }
}
