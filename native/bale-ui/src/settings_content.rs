//! What Settings and the pages drawn like it show and tell their host, without a call of Windows: `win/settings.rs` draws
//! it. Settings' logic (native/bale-app) makes it, and the C functions for the pages that are still C#.

use crate::settings::Look;

/// What a choice panel shows (ui-pages.md B.2 item 8, PM-Settings-2).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChoiceData {
    pub title: String,
    pub hint: String,
    pub options: Vec<String>,
    /// The current value's option, if any: it has the check, and focus starts on it.
    pub selected: Option<usize>,
    /// Checked indices for a checklist; selecting a row leaves the panel open.
    pub checks: Option<Vec<usize>>,
    /// A subtitle look picker's preview for each option (empty: no preview), shown above the options for the focused
    /// one.
    pub previews: Vec<Look>,
    /// The preview's text.
    pub sample: String,
}

impl ChoiceData {
    /// The option has the check.
    pub fn checked(&self, index: usize) -> bool {
        self.checks
            .as_ref()
            .map_or(self.selected == Some(index), |checks| {
                checks.contains(&index)
            })
    }
}
