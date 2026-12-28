//! What the drawn page shows.

use std::collections::HashMap;

use bale_core::home_layout::{self, Editor, RowPreview};
use bale_core::region_formats::Grouping;
use ui::home_sections_content::{Content, Mode as Drawn, Row};

use super::{HomeSectionsPage, Mode, Pill};

pub const TITLE: &str = "Customize Home";

const NO_ROWS: &str = "No rows on this page yet. Select Add row to add your first row.";
const REST_HINT: &str = "Select to move this row · Right for row options · Back when done";
const GRABBED_HINT: &str = "Up or Down to move · Select to place · Back to cancel";
const PANEL_HINT: &str = "Select to choose · Back to close";
/// While there are no rows that could be changed.
const NO_LAYOUT_HINT: &str = "Back when done";

impl HomeSectionsPage {
    pub(super) fn content(&self) -> Content {
        let editor = self.editor.as_ref();
        let rows: Vec<Row> = editor.map_or_else(Vec::new, |editor| {
            let rows = editor.shown();
            rows.map(|row| shown(row, &self.previews, &self.thousands))
                .collect()
        });
        let visible = editor.map_or(0, |editor| editor.visible().count());
        let hidden = rows.len() - visible;
        Content {
            mode: match self.mode {
                Mode::Loading => Drawn::Loading,
                Mode::Rest => Drawn::Rest,
                Mode::Grabbed { .. } => Drawn::Grabbed,
                Mode::Busy(_) => Drawn::Busy,
                Mode::Panel(_) | Mode::Question => Drawn::Panel,
            },
            title: TITLE.to_owned(),
            pills: Pill::ALL.map(|pill| pill.label().to_owned()).to_vec(),
            visible,
            heading: match hidden {
                0 => String::new(),
                hidden => format!("HIDDEN ({hidden})"),
            },
            message: self.message(editor).map(str::to_owned),
            rows,
            hint: self.hint.to_owned(),
            hint_error: self.is_at_rest() && self.error.is_some(),
        }
    }

    fn message(&self, editor: Option<&Editor>) -> Option<&'static str> {
        let has_no_rows = editor.is_some_and(|editor| editor.rows().is_empty());
        self.message.or(has_no_rows.then_some(NO_ROWS))
    }

    /// The question lies over a page at rest.
    fn is_at_rest(&self) -> bool {
        matches!(self.mode, Mode::Rest | Mode::Question)
    }

    /// None: the line stays as it is. After a reset it still says so while the rows are read.
    pub(super) fn hint_now(&self) -> Option<&'static str> {
        Some(match self.mode {
            Mode::Loading => return None,
            Mode::Busy(text) => text,
            Mode::Grabbed { .. } => GRABBED_HINT,
            Mode::Panel(_) => PANEL_HINT,
            Mode::Rest | Mode::Question => match (self.error, &self.editor) {
                (Some(error), _) => error,
                (None, Some(_)) => REST_HINT,
                (None, None) => NO_LAYOUT_HINT,
            },
        })
    }
}

/// TVHomeCustomizeOverlay.effectiveTitle: a row has the name Home shows for it, such as a season's.
fn shown(
    row: &home_layout::Row,
    previews: &HashMap<String, RowPreview>,
    thousands: &Grouping,
) -> Row {
    let preview = previews.get(&row.id);
    let title = preview.map(|preview| preview.title.clone());
    let name = title
        .filter(|title| !title.is_empty())
        .unwrap_or_else(|| row.name());
    let tag = if row.is_custom { "Yours" } else { "Server" };
    let count = match preview.map_or(0, |preview| preview.count) {
        0 => String::new(),
        count => thousands.counted(count, "title", "titles"),
    };
    let hidden = if row.hidden { "Hidden" } else { "" };
    let mut label = vec![name.as_str(), tag, &count, hidden];
    label.retain(|part| !part.is_empty());
    let label = label.join(", ");
    let pictures = preview.map_or(&[][..], |preview| &preview.pictures);
    Row {
        label,
        name,
        tag: tag.to_owned(),
        count,
        hidden: row.hidden,
        thumbs: pictures
            .iter()
            .map(|picture| picture.url().to_owned())
            .collect(),
    }
}
