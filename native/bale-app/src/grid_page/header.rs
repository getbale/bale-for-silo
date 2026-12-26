//! A grid page's title line: the pills, the count and the caption (ui-pages.md B.2 item 1).

use bale_core::grid_calls::Browse;
use ui::grid_content::{Control, Header, Letters};
use ui::icon::Glyph;

use super::filter;
use super::source::Source;

/// What a pill does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pill {
    Movies,
    TvShows,
    Sort,
    Filter,
    Clear,
    /// "Jump to letter", which the drawn page opens itself.
    Jump,
}

/// The pills of a page whose query is `query`, in their order.
pub fn pills(source: &Source, query: Option<&Browse>) -> Vec<Pill> {
    let Some(query) = query else {
        return Vec::new();
    };
    let mut pills = Vec::new();
    if source.shows_kinds() {
        pills.extend([Pill::Movies, Pill::TvShows]);
    }
    pills.extend([Pill::Sort, Pill::Filter]);
    if query.filter.has_facets() {
        pills.push(Pill::Clear);
    }
    if source.is_library() {
        pills.push(Pill::Jump);
    }
    pills
}

/// The title line with those pills. `query` is what they stand for.
pub fn header(
    source: &Source,
    query: Option<&Browse>,
    pills: &[Pill],
    count: Option<String>,
    caption: Option<String>,
) -> Header {
    let controls = query.map_or(Vec::new(), |query| {
        let pills = pills.iter();
        pills.map(|pill| control(*pill, source, query)).collect()
    });
    let jump = pills.iter().position(|pill| *pill == Pill::Jump);
    Header {
        count,
        caption,
        controls,
        letters: jump.zip(query).map(|(jump, query)| Letters {
            jump: Some(jump),
            chosen: filter::letter_of(query.name_prefix.as_deref()),
        }),
        field: None,
    }
}

fn control(pill: Pill, source: &Source, query: &Browse) -> Control {
    let plain = |label: &str, glyph| Control {
        label: label.to_owned(),
        glyph,
        name: label.to_owned(),
        ..Control::default()
    };
    let of_kind = |label, kind| Control {
        active: query.media_type.as_deref() == Some(kind),
        ..plain(label, None)
    };
    match pill {
        Pill::Movies => of_kind("Movies", "movie"),
        Pill::TvShows => of_kind("TV Shows", "series"),
        Pill::Sort => {
            let (field, direction) = filter::sort_labels(source, &query.filter);
            let label = format!("Sort · {field}");
            Control {
                name: format!("{label}, {direction}"),
                detail: Some(direction.to_owned()),
                ..plain(&label, Some(Glyph::Sort))
            }
        }
        Pill::Filter => match filter::active_facets(&query.filter) {
            0 => plain("Filter", Some(Glyph::Filter)),
            active => Control {
                badge: Some(active.to_string()),
                active: true,
                name: format!("Filter, {active} active"),
                ..plain("Filter", Some(Glyph::Filter))
            },
        },
        Pill::Clear => plain("Clear filters", Some(Glyph::Clear)),
        Pill::Jump => plain("Jump to letter", None),
    }
}
