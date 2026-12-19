//! The top bar's and the back bar's tab places (ui-components B.4 Top bar, Back bar), in epx. Plain Rust; `win::topbar`
//! draws them.
//!
//! A free tab belongs to the one group centred on the bar. An anchored tab (the back bar's Back) keeps its outer
//! right edge where the host puts it and grows toward the centre when it expands.

/// One tab's width now and, for an anchored tab, its fixed right edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub width: f32,
    pub right: Option<f32>,
}

/// Each tab's left edge, in the order given: anchored tabs end on their right edge; the free ones form one group,
/// `gap` apart, centred on `center`.
pub fn lefts(center: f32, gap: f32, tabs: &[Place]) -> Vec<f32> {
    let free: Vec<f32> = tabs
        .iter()
        .filter(|t| t.right.is_none())
        .map(|t| t.width)
        .collect();
    let total = free.iter().sum::<f32>() + gap * free.len().saturating_sub(1) as f32;
    let mut x = center - total / 2.0;
    tabs.iter()
        .map(|t| match t.right {
            Some(right) => right - t.width,
            None => {
                let left = x;
                x += t.width + gap;
                left
            }
        })
        .collect()
}

/// An anchored tab's box at its widest (`[x, y, width, height]`): what a toast beside it leaves room for (ui-components
/// B.3 item 6, measured from the control at its focused width).
pub fn widest(right: f32, top: f32, height: f32, expanded_width: f32) -> [f32; 4] {
    [right - expanded_width, top, expanded_width, height]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn free_tabs_centre_as_one_group() {
        let tabs = [
            Place {
                width: 28.0,
                right: None,
            },
            Place {
                width: 70.0,
                right: None,
            },
        ];
        assert_eq!(lefts(100.0, 6.0, &tabs), vec![48.0, 82.0]);
    }

    #[test]
    fn an_anchored_tab_keeps_its_right_edge_and_grows_toward_the_centre() {
        let rest = [Place {
            width: 28.0,
            right: Some(906.0),
        }];
        let focused = [Place {
            width: 64.0,
            right: Some(906.0),
        }];
        assert_eq!(lefts(480.0, 6.0, &rest), vec![878.0]);
        assert_eq!(lefts(480.0, 6.0, &focused), vec![842.0]);
    }

    #[test]
    fn an_anchored_tab_does_not_move_the_group() {
        let tabs = [
            Place {
                width: 28.0,
                right: None,
            },
            Place {
                width: 40.0,
                right: Some(900.0),
            },
        ];
        assert_eq!(lefts(100.0, 6.0, &tabs), vec![86.0, 860.0]);
    }

    #[test]
    fn the_widest_box_ends_on_the_right_edge() {
        assert_eq!(widest(906.0, 27.0, 28.0, 64.0), [842.0, 27.0, 64.0, 28.0]);
    }
}
