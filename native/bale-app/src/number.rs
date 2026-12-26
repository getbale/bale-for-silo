//! Counts that can run large, with the thousands separator of the console's language (Android's LocaleFormat.groupedCount).
//! Years, codes and episode numbers stay ungrouped.

use serde::Deserialize;

/// How a language groups digits, as .NET's NumberFormatInfo says it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Grouping {
    pub separator: String,
    /// Sizes of the groups from the right. The last one repeats; 0 ends the grouping.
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
