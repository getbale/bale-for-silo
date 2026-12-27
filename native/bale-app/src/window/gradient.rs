//! The accent gradient behind the pages (ui-tokens §2.2, Accent gradient): the viewer's accent backdrop glowing over the page
//! background. Places and sizes are parts of the window's.

use ui::layout::color;

const OPACITY: f64 = 0.40;
pub const CENTRE: [f32; 2] = [0.30, 0.10];
pub const RADII: [f32; 2] = [1.20, 0.90];
/// Where on the radius only the page background is left.
pub const CLEAR_AT: f32 = 0.70;

/// The largest picture of it, however fine the window's pixels are.
const LARGEST: (f32, f32) = (960.0, 540.0);

/// The colour at its centre, as ARGB: the backdrop over the page background.
pub fn centre_color(backdrop: u32) -> u32 {
    let blend = |shift: u32| {
        let channel = |argb: u32| f64::from((argb >> shift) & 0xFF);
        let page = channel(color::PAGE);
        let blended = page + (channel(backdrop) - page) * OPACITY;
        (blended.round_ties_even() as u32) << shift
    };
    0xFF00_0000 | blend(16) | blend(8) | blend(0)
}

/// The size of its picture for a window of this size in the host's units, of `scale` pixels each: half the pixels in each
/// direction, with each of them drawn as four.
pub fn picture_size((width, height): (f32, f32), scale: f32) -> (u32, u32) {
    let scale = (scale / 2.0).min((LARGEST.0 / width).min(LARGEST.1 / height));
    let fit = |length: f32, most: f32| ((length * scale).ceil().clamp(1.0, most)) as u32;
    (fit(width, LARGEST.0), fit(height, LARGEST.1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_centre_is_the_backdrop_over_the_page() {
        // AccentMarkTests has the same.
        assert_eq!(centre_color(color::PAGE), color::PAGE);
        assert_eq!(centre_color(0xFF31_7E9D), 0xFF1B_3A48);
    }

    #[test]
    fn its_picture_has_half_the_windows_pixels() {
        assert_eq!(picture_size((960.0, 540.0), 2.0), (960, 540));
        assert_eq!(picture_size((960.0, 540.0), 4.0), (960, 540));
        assert_eq!(picture_size((1920.0, 1080.0), 1.0), (960, 540));
        assert_eq!(picture_size((800.0, 600.0), 1.0), (400, 300));
        assert_eq!(picture_size((1.0, 1.0), 1.0), (1, 1));
    }
}
