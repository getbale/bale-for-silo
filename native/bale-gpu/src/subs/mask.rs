//! What a text renderer gives the overlay to draw: masks of one colour each, in drawing order.

/// How much of each pixel one colour covers, in a rectangle of the frame. It is not empty.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mask<'a> {
    /// Its left and top edge in frame pixels, which can lie outside the frame.
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    /// Bytes from one row to the next.
    pub stride: usize,
    /// A byte for each pixel, 255 where it is covered. The last row ends with its last pixel.
    pub coverage: &'a [u8],
    /// `0xRRGGBBTT`, TT = transparency (`subs::premultiplied`).
    pub color: u32,
}

impl<'a> Mask<'a> {
    /// The coverage of each row, top to bottom.
    pub fn rows(&self) -> impl Iterator<Item = &'a [u8]> + use<'a> {
        let width = self.width as usize;
        // Every row starts `stride` bytes after the last one; the last row may have only its pixels.
        self.coverage
            .chunks(self.stride)
            .map(move |row| &row[..width])
    }

    /// Its first row in the frame, and the one after its last.
    pub fn edges(&self) -> (f32, f32) {
        (self.y as f32, (self.y + self.height as i32) as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_leave_out_what_lies_between_them() {
        let mask = Mask {
            x: 4,
            y: -2,
            width: 2,
            height: 3,
            stride: 4,
            coverage: &[1, 2, 0, 0, 3, 4, 0, 0, 5, 6],
            color: 0,
        };
        let rows: Vec<&[u8]> = mask.rows().collect();
        assert_eq!(rows, [[1, 2], [3, 4], [5, 6]]);
        assert_eq!(mask.edges(), (-2.0, 1.0));
    }
}
