//! A QR code as it is drawn: dark squares on a light ground, with the light edge around them that a camera needs.

/// A code's squares, its edge included.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QrCode {
    side: usize,
    /// Row by row; true: dark.
    squares: Vec<bool>,
}

/// Dark squares side by side in a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Run {
    pub row: usize,
    /// The first of them, and the one after the last.
    pub from: usize,
    pub to: usize,
}

impl QrCode {
    /// `edge`: how many light squares are around the code, which is `size` squares across.
    pub fn new(size: usize, edge: usize, is_dark: impl Fn(usize, usize) -> bool) -> Self {
        let side = size + 2 * edge;
        let inside = |at: usize| at.checked_sub(edge).filter(|at| *at < size);
        let square = |at: usize| match (inside(at % side), inside(at / side)) {
            (Some(x), Some(y)) => is_dark(x, y),
            _ => false,
        };
        Self {
            side,
            squares: (0..side * side).map(square).collect(),
        }
    }

    /// How many squares it is across and down.
    pub fn side(&self) -> usize {
        self.side
    }

    pub fn rows(&self) -> impl Iterator<Item = &[bool]> {
        self.squares.chunks(self.side.max(1))
    }

    /// The dark squares. Those side by side are drawn as one: there is no seam between them.
    pub fn runs(&self) -> Vec<Run> {
        let mut runs = Vec::new();
        for (row, squares) in self.rows().enumerate() {
            let mut at = 0;
            for same in squares.chunk_by(|one, next| one == next) {
                let (from, to) = (at, at + same.len());
                if same[0] {
                    runs.push(Run { row, from, to });
                }
                at = to;
            }
        }
        runs
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_edge_is_light_and_neighbours_are_one() {
        let code = QrCode::new(3, 1, |x, y| y == 0 || (x, y) == (1, 2));
        assert_eq!(code.side(), 5);
        let run = |row, from, to| Run { row, from, to };
        assert_eq!(code.runs(), [run(1, 1, 4), run(3, 2, 3)]);
    }

    #[test]
    fn nothing_has_no_squares() {
        assert_eq!(QrCode::default().runs(), []);
    }
}
