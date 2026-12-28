//! The graphics memory of the film's picture, for bale_gpu's count: Media Foundation makes those surfaces, and tells nobody how many.

/// As many as there are at least.
const SURFACES: i64 = 2;
/// bale_gpu's number for surfaces with 16 bits for each colour. The others have a pixel in four bytes.
const FP16: u32 = 1;

/// Of one film.
#[derive(Debug, Default)]
pub struct PictureMemory {
    /// Known once there is a picture.
    format: Option<u32>,
    bytes: i64,
}

/// What the count goes up or down by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Change {
    pub bytes: i64,
    pub surfaces: i32,
}

impl PictureMemory {
    /// The film has its picture, of this size in pixels.
    pub fn comes(&mut self, format: u32, size: (u32, u32)) -> Option<Change> {
        self.format = Some(format);
        self.resized(size)
    }

    pub fn resized(&mut self, (width, height): (u32, u32)) -> Option<Change> {
        let format = self.format?;
        let pixels = i64::from(width).saturating_mul(i64::from(height));
        if pixels == 0 {
            return None;
        }
        let of_pixel = if format == FP16 { 8 } else { 4 };
        let bytes = pixels.saturating_mul(of_pixel * SURFACES);
        let is_new = self.bytes == 0;
        let more = bytes - std::mem::replace(&mut self.bytes, bytes);
        Some(Change {
            bytes: more,
            surfaces: if is_new { SURFACES as i32 } else { 0 },
        })
    }

    pub fn goes(&mut self) -> Option<Change> {
        let counted = std::mem::take(self).bytes;
        (counted > 0).then_some(Change {
            bytes: -counted,
            surfaces: -(SURFACES as i32),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn change(bytes: i64, surfaces: i32) -> Option<Change> {
        Some(Change { bytes, surfaces })
    }

    #[test]
    fn a_picture_is_counted_from_its_coming_to_its_end() {
        let mut memory = PictureMemory::default();
        // The page has a size before there is any picture.
        assert_eq!(memory.resized((1920, 1080)), None);
        assert_eq!(memory.goes(), None);
        let hd = 1920 * 1080 * 4 * 2;
        assert_eq!(memory.comes(0, (1920, 1080)), change(hd, 2));
        assert_eq!(memory.resized((3840, 2160)), change(3 * hd, 0));
        assert_eq!(memory.resized((0, 2160)), None);
        assert_eq!(memory.resized((1920, 1080)), change(-3 * hd, 0));
        assert_eq!(memory.goes(), change(-hd, -2));
        assert_eq!(memory.goes(), None);
        assert_eq!(memory.resized((1920, 1080)), None);
    }

    #[test]
    fn a_pixel_with_sixteen_bits_for_each_colour_is_twice_as_large() {
        for (format, bytes) in [(0, 4), (1, 8), (2, 4)] {
            let mut memory = PictureMemory::default();
            assert_eq!(memory.comes(format, (10, 1)), change(10 * bytes * 2, 2));
        }
        let mut memory = PictureMemory::default();
        let most = memory.comes(1, (u32::MAX, u32::MAX)).unwrap();
        assert_eq!(most.bytes, i64::MAX);
    }
}
