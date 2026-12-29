//! `stats-rows`: which rows of the statistics the pane on screen leaves out (`crate::player_stats::debug_pane`). `stats` has
//! every row and marks these.

use std::sync::{Mutex, MutexGuard, PoisonError};

use super::Around;
use super::answer::Answer;
use super::playing::NO_PAGE;
use super::request::Request;

const USAGE: &str = "expected list|hide <labels>|show <labels>|only <labels>|reset; labels are one non-empty comma-separated argument\n";
const UPDATED: &str = "Overlay rows updated (memory only; resets on app restart)\n";

/// Every row there can be, so that a label isn't called unknown before a film has its row.
const KNOWN: &[&str] = &[
    "Backend",
    "Route",
    "Playback",
    "Video",
    "Dynamic range",
    "Audio",
    "Subtitles",
    "Playback rate",
    "Diagnostics",
    "Playback status",
    "Network throughput",
    "Dropped frames",
    "Missed frames",
    "Stage GPU",
    "Tone-map peak",
    "Stalls",
    "Dropped (engine)",
    "Decode rate",
    "Decoder discarded",
    "Starved",
    "Playback time",
    "Player",
    "Engine frames",
    "Delivery",
    "Source",
    "Media bitrate",
    "Buffering",
    "HDR output",
    "Display mode",
    "Late frames",
    "Stream waits",
    "Read-ahead",
    "Stream reads",
    "FFmpeg HDR",
    "Video media type (track)",
    "Video media type (mss)",
    "Xbox memory",
    "Delivered ahead",
    "CPU",
    "AV1 decoder",
];

/// The rows that the pane leaves out. Whatever plays, and until the program ends.
#[derive(Debug, Default)]
pub struct HiddenRows(Mutex<Hidden>);

#[derive(Debug, Default)]
struct Hidden {
    /// The labels are those that are shown, so that a row that comes later stays hidden too.
    is_only: bool,
    labels: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Change {
    Hide,
    Show,
    Only,
    Reset,
}

/// What somebody asks for, and the labels it is about.
#[derive(Debug, PartialEq, Eq)]
enum Asked {
    List,
    Change(Change, Vec<String>),
}

impl HiddenRows {
    pub const fn new() -> Self {
        Self(Mutex::new(Hidden {
            is_only: false,
            labels: Vec::new(),
        }))
    }

    fn lock(&self) -> MutexGuard<'_, Hidden> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn hides(&self, label: &str) -> bool {
        let hidden = self.lock();
        contains(&hidden.labels, label) != hidden.is_only
    }

    #[cfg(test)]
    pub fn hide(&self, label: &str) {
        self.change(Change::Hide, vec![label.to_owned()]);
    }

    #[cfg(test)]
    pub fn show_only(&self, label: &str) {
        self.change(Change::Only, vec![label.to_owned()]);
    }

    fn change(&self, change: Change, labels: Vec<String>) {
        let mut hidden = self.lock();
        match change {
            Change::Hide | Change::Show => {
                // Of rows that alone are shown, one is hidden by no longer being named.
                let is_named = (change == Change::Hide) != hidden.is_only;
                hidden.labels.retain(|known| !contains(&labels, known));
                if is_named {
                    hidden.labels.extend(labels);
                }
            }
            Change::Only => {
                *hidden = Hidden {
                    is_only: true,
                    labels,
                }
            }
            Change::Reset => *hidden = Hidden::default(),
        }
    }
}

fn contains(labels: &[String], label: &str) -> bool {
    labels.iter().any(|named| named.eq_ignore_ascii_case(label))
}

pub fn answer(request: &Request, around: &impl Around) -> Answer {
    let asked = match request.method.as_str() {
        "GET" => Some(Asked::List),
        _ if !request.query.has_only(&["action", "labels"]) => None,
        _ => read(request.query.get("action"), request.query.get("labels")),
    };
    let Some(asked) = asked else {
        return Answer::bad(USAGE);
    };
    let rows: Option<Vec<String>> = match around.player_rows() {
        Ok(rows) => rows.map(|rows| rows.into_iter().map(|(label, _)| label).collect()),
        Err(refused) => return refused,
    };
    let hidden = around.media().hidden_rows();
    let Asked::Change(change, labels) = asked else {
        return Answer::ok(describe(rows.as_deref(), hidden));
    };
    let unknown = unknown(&labels, rows.as_deref().unwrap_or_default());
    hidden.change(change, labels);
    if let Err(refused) = around.show_other_rows() {
        return refused;
    }
    let rows = describe(rows.as_deref(), hidden);
    Answer::ok(format!("{UPDATED}{rows}Unknown labels: {unknown}\n"))
}

/// None: a slip, which changes nothing.
fn read(action: Option<&str>, labels: Option<&str>) -> Option<Asked> {
    let change = match (action?, labels) {
        ("list", None) => return Some(Asked::List),
        ("reset", None) => return Some(Asked::Change(Change::Reset, Vec::new())),
        ("hide", Some(_)) => Change::Hide,
        ("show", Some(_)) => Change::Show,
        ("only", Some(_)) => Change::Only,
        _ => return None,
    };
    let labels = labels?;
    if labels.contains(char::is_control) {
        return None;
    }
    let labels: Vec<_> = labels.split(',').map(str::trim).collect();
    let is_whole = labels.iter().all(|label| !label.is_empty());
    is_whole.then(|| Asked::Change(change, labels.into_iter().map(str::to_owned).collect()))
}

/// The labels that no row has, each once, or "none".
fn unknown(labels: &[String], rows: &[String]) -> String {
    let mut unknown: Vec<String> = Vec::new();
    for label in labels {
        let is_known = KNOWN.iter().any(|known| known.eq_ignore_ascii_case(label));
        if !is_known && !contains(rows, label) && !contains(&unknown, label) {
            unknown.push(label.clone());
        }
    }
    if unknown.is_empty() {
        return "none".to_owned();
    }
    unknown.join(", ")
}

fn describe(rows: Option<&[String]>, hidden: &HiddenRows) -> String {
    let Some(rows) = rows else {
        return NO_PAGE.to_owned();
    };
    if rows.is_empty() {
        return "no current stat rows\n".to_owned();
    }
    let line = |label: &String| {
        let is_on = if hidden.hides(label) { "off" } else { "on" };
        format!("{label}: {is_on}\n")
    };
    rows.iter().map(line).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(labels: &str) -> Vec<String> {
        labels.split(',').map(str::to_owned).collect()
    }

    fn hidden(changes: &[(Change, &str)]) -> HiddenRows {
        let hidden = HiddenRows::new();
        for (change, labels) in changes {
            hidden.change(*change, named(labels));
        }
        hidden
    }

    /// The labels among these that are hidden.
    fn left_out(hidden: &HiddenRows, labels: &str) -> String {
        let labels = labels.split(',').filter(|label| hidden.hides(label));
        labels.collect::<Vec<_>>().join(",")
    }

    #[test]
    fn a_row_is_hidden_and_shown_by_its_whole_label_in_whatever_letters() {
        assert_eq!(
            left_out(&HiddenRows::new(), "Video,CPU,Dropped (engine)"),
            ""
        );
        let twice = [
            (Change::Hide, "read-ahead,CPU,read-ahead"),
            (Change::Hide, "READ-AHEAD"),
        ];
        let rows = "Read-ahead,Read,cpu,CPU time,Stream reads";
        assert_eq!(left_out(&hidden(&twice), rows), "Read-ahead,cpu");
        let shown = hidden(&[
            (Change::Hide, "read-ahead,CPU"),
            (Change::Show, "READ-AHEAD"),
            (Change::Show, "Read-ahead"),
        ]);
        assert_eq!(left_out(&shown, rows), "cpu");
    }

    #[test]
    fn of_rows_that_alone_are_shown_every_other_stays_hidden() {
        let rows = "CPU,Future row,Stream reads,Later row";
        let only = (Change::Only, "cpu,Future row");
        let first = hidden(&[(Change::Hide, "CPU"), only]);
        assert_eq!(left_out(&first, rows), "Stream reads,Later row");
        let turned = hidden(&[
            only,
            (Change::Hide, "CPU,Future row"),
            (Change::Show, "Stream reads,Later row"),
        ]);
        assert_eq!(left_out(&turned, rows), "CPU,Future row");
        let reset = hidden(&[only, (Change::Reset, "")]);
        assert_eq!(left_out(&reset, rows), "");
    }

    #[test]
    fn a_label_nobody_knows_is_said_once() {
        let labels = named("Future (decoder),cpu,future (DECODER),Own row");
        let rows = named("own ROW");
        assert_eq!(unknown(&labels, &rows), "Future (decoder)");
        assert_eq!(unknown(&named("CPU,Read-ahead"), &[]), "none");
        assert_eq!(unknown(&named("x,y"), &[]), "x, y");
    }

    #[test]
    fn a_slip_is_no_change() {
        assert_eq!(read(Some("list"), None), Some(Asked::List));
        let reset = Asked::Change(Change::Reset, Vec::new());
        assert_eq!(read(Some("reset"), None), Some(reset));
        let hide = Asked::Change(Change::Hide, named("read-ahead,CPU"));
        assert_eq!(read(Some("hide"), Some(" read-ahead , CPU")), Some(hide));
        let slips = [
            (None, None),
            (Some(""), None),
            (Some("unknown"), Some("CPU")),
            (Some("HIDE"), Some("CPU")),
            (Some("hide"), None),
            (Some("show"), Some("")),
            (Some("only"), Some(" ")),
            (Some("hide"), Some(",CPU")),
            (Some("hide"), Some("CPU,")),
            (Some("show"), Some("CPU, ,Read-ahead")),
            (Some("only"), Some("CPU,,Read-ahead")),
            (Some("hide"), Some("CPU\nRead-ahead")),
            (Some("hide"), Some("CPU\t")),
            (Some("reset"), Some("")),
            (Some("reset"), Some("CPU")),
            (Some("list"), Some("CPU")),
        ];
        for (action, labels) in slips {
            assert_eq!(read(action, labels), None, "{action:?} {labels:?}");
        }
    }

    #[test]
    fn every_row_that_only_some_films_have_is_known() {
        for label in [
            "Stage GPU",
            "Tone-map peak",
            "Late frames",
            "Video media type (mss)",
        ] {
            assert!(KNOWN.contains(&label), "{label}");
        }
    }
}
