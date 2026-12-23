//! Rows of pills of which the focused one is wide: the season tabs (ui-components B.4 Season tabs) and the title page's
//! action row (ui-pages B.1 "Action row"). Plain Rust, in the backend's pixels: where every part and pill ends up;
//! `win::detail` draws them and moves them there.

use crate::detail_page::ActionKind;

/// A pill's width at rest and while it is the wide one.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Widths {
    pub rest: f32,
    pub wide: f32,
}

/// Each pill's left edge and width, in a row from `left` with `gap` between them and pill `wide` at its wide width.
pub fn places(
    left: f32,
    gap: f32,
    pills: impl IntoIterator<Item = Widths>,
    wide: Option<usize>,
) -> Vec<(f32, f32)> {
    let mut x = left;
    pills
        .into_iter()
        .enumerate()
        .map(|(i, pill)| {
            let width = if wide == Some(i) {
                pill.wide
            } else {
                pill.rest
            };
            let at = x;
            x += width + gap;
            (at, width)
        })
        .collect()
}

/// A season tab: its name between its side paddings, and while it is wide its count (0 for none) after the name.
pub fn season_tab(pad: f32, name: f32, count: f32) -> Widths {
    let rest = pad + name + pad;
    Widths {
        rest,
        wide: rest + count,
    }
}

/// An action button's measures: its height (a circle's width too), its icon, its side padding, and the gap before its
/// label and its time left.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ButtonSizes {
    pub height: f32,
    pub icon: f32,
    pub pad: f32,
    pub gap: f32,
}

/// Where an action button's icon, label and time left start in it, the same at both widths.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Button {
    pub icon: f32,
    pub label: f32,
    pub detail: f32,
    pub widths: Widths,
}

/// The button of `kind` whose label is `label` wide, and its time left `detail` when it has one: a labelled kind always
/// shows them; the others are circles that show their label while they are wide, and "…" has none to show.
pub fn button(kind: ActionKind, sizes: ButtonSizes, label: f32, detail: Option<f32>) -> Button {
    let inset = if kind.labelled() {
        sizes.pad
    } else {
        ((sizes.height - sizes.icon) / 2.0).round()
    };
    let label_at = match kind.icon() {
        Some(_) => inset + sizes.icon + sizes.gap,
        None => inset,
    };
    let detail_at = label_at + label + sizes.gap;
    let end = detail.map_or(label_at + label, |detail| detail_at + detail);
    let wide = match kind {
        ActionKind::More => sizes.height,
        _ => end + sizes.pad,
    };
    let rest = if kind.labelled() { wide } else { sizes.height };
    Button {
        icon: inset,
        label: label_at,
        detail: detail_at,
        widths: Widths { rest, wide },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::icon::Icon;

    const SIZES: ButtonSizes = ButtonSizes {
        height: 40.0,
        icon: 12.0,
        pad: 16.0,
        gap: 8.0,
    };

    fn fixed(width: f32) -> Widths {
        Widths {
            rest: width,
            wide: width,
        }
    }

    #[test]
    fn the_wide_pill_moves_the_ones_after_it_and_none_before_it() {
        let play = fixed(100.0);
        let circle = Widths {
            rest: 40.0,
            wide: 120.0,
        };
        let row = |wide| places(54.0, 8.0, [play, circle, circle, fixed(40.0)], wide);
        let rest = [(54.0, 100.0), (162.0, 40.0), (210.0, 40.0), (258.0, 40.0)];
        assert_eq!(row(None), rest);
        assert_eq!(row(Some(0)), rest);
        assert_eq!(
            row(Some(1)),
            [(54.0, 100.0), (162.0, 120.0), (290.0, 40.0), (338.0, 40.0)]
        );
        assert_eq!(
            row(Some(2)),
            [(54.0, 100.0), (162.0, 40.0), (210.0, 120.0), (338.0, 40.0)]
        );
        assert_eq!(row(Some(3)), rest);
        assert!(places(54.0, 8.0, [], Some(0)).is_empty());
    }

    #[test]
    fn a_season_tab_has_room_for_its_count_only_while_it_is_wide() {
        let tab = season_tab(16.0, 60.0, 70.0);
        assert_eq!((tab.rest, tab.wide), (92.0, 162.0));
        assert_eq!(season_tab(16.0, 60.0, 0.0), fixed(92.0));
    }

    #[test]
    fn a_secondary_action_is_a_circle_with_its_icon_in_place_until_it_is_wide() {
        for kind in [
            ActionKind::Restart,
            ActionKind::Trailer,
            ActionKind::Watchlist { on: true },
        ] {
            let b = button(kind, SIZES, 50.0, None);
            assert_eq!((b.icon, b.label), (14.0, 34.0));
            // The label ends one side padding before the edge.
            assert_eq!((b.widths.rest, b.widths.wide), (40.0, 100.0));
        }
        // No label to show: a circle always.
        let more = button(ActionKind::More, SIZES, 30.0, None);
        assert_eq!((more.icon, more.widths), (14.0, fixed(40.0)));
    }

    #[test]
    fn a_labelled_action_never_changes_its_width() {
        let play = button(ActionKind::Play, SIZES, 60.0, None);
        assert_eq!((play.icon, play.label), (16.0, 36.0));
        assert_eq!(play.widths, fixed(112.0));
        // Resume: the time left one gap after the label.
        let resume = button(ActionKind::Play, SIZES, 60.0, Some(45.0));
        assert_eq!((resume.detail, resume.widths), (104.0, fixed(165.0)));
        for kind in [
            ActionKind::Request,
            ActionKind::Status { icon: Icon::Clock },
            ActionKind::Cancel,
            ActionKind::Follow { on: false },
        ] {
            assert_eq!(button(kind, SIZES, 60.0, None).widths, fixed(112.0));
        }
        // No icon: the label in its place.
        let soon = button(ActionKind::ComingSoon, SIZES, 60.0, None);
        assert_eq!((soon.label, soon.widths), (16.0, fixed(92.0)));
    }
}
