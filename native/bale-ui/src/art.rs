//! Card art made from other art (ui-components.md "Wide card art", ui-pages.md B.2 item 6): a title's logo centred over
//! its wide art (or poster) blurred and dimmed, the logo under a soft shadow; or its whole poster over its own edges.
//! Pixels are premultiplied BGRA rows.

use crate::card_art::GapLook;

/// A picture: `height` rows of `width` premultiplied BGRA pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    pub width: usize,
    pub height: usize,
    pub data: Vec<u8>,
}

impl Image {
    pub fn clear(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            data: vec![0; width * height * 4],
        }
    }
}

/// How the logo meets the card: its box (a share of the card's width and height), the background's blur and
/// brightness, the logo shadow's blur and opacity. Blurs are Gaussian standard deviations in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TitleArtLook {
    pub logo_box: (f32, f32),
    pub blur: f32,
    pub brightness: f32,
    pub shadow_blur: f32,
    pub shadow_opacity: f32,
}

/// The sides of a whole poster's card: the blur (a Gaussian's standard deviation in pixels) and brightness of the
/// poster's edges.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PosterLook {
    pub blur: f32,
    pub brightness: f32,
}

/// The logo box's size in a `width` x `height` card.
pub fn logo_box(look: &TitleArtLook, width: usize, height: usize) -> (u32, u32) {
    (
        ((width as f32 * look.logo_box.0).round() as u32).max(1),
        ((height as f32 * look.logo_box.1).round() as u32).max(1),
    )
}

/// The card: `background` (already the card's size, cover-fitted) blurred and dimmed, or clear when there is none (the
/// card's rest fill shows through), and `logo` (fitted inside its box) centred over it under its shadow.
pub fn title_art(
    background: Option<Image>,
    logo: Option<&Image>,
    (width, height): (usize, usize),
    look: &TitleArtLook,
) -> Image {
    let mut card = match background {
        Some(mut art) if art.width == width && art.height == height => {
            blur(&mut art, look.blur);
            dim(&mut art, look.brightness);
            art
        }
        _ => Image::clear(width, height),
    };
    // No logo (title art off): the blurred, dimmed background alone.
    let Some(logo) = logo else {
        return card;
    };
    let x = (width as isize - logo.width as isize) / 2;
    let y = (height as isize - logo.height as isize) / 2;
    let (shadow, pad) = shadow(logo, look.shadow_blur, look.shadow_opacity);
    over(&mut card, &shadow, x - pad as isize, y - pad as isize);
    over(&mut card, logo, x, y);
    card
}

/// The card: `poster` (already fitted inside it) sharp in its centre, each side filled with the poster's outermost
/// column there stretched across, blurred and dimmed. What a lower poster leaves above and below stays clear, as do
/// the poster's own clear pixels (the card's rest fill shows through).
pub fn whole_poster(poster: &Image, (width, height): (usize, usize), look: &PosterLook) -> Image {
    let mut card = Image::clear(width, height);
    if poster.width == 0 || poster.height == 0 {
        return card;
    }
    let x = (width as isize - poster.width as isize) / 2;
    let y = (height as isize - poster.height as isize) / 2;
    let left = x.max(0) as usize;
    let right = width.saturating_sub(left + poster.width);
    for (column, at, across) in [(0, 0, left), (poster.width - 1, width - right, right)] {
        // Every pixel of a row is the same, so blurring the column and then stretching it is the strip blurred.
        let mut edge = Image::clear(1, poster.height);
        for (row, pixel) in edge.data.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let from = (row * poster.width + column) * 4;
            pixel.copy_from_slice(&poster.data[from..from + 4]);
        }
        blur(&mut edge, look.blur);
        darken(&mut edge, look.brightness);
        for i in 0..across {
            over(&mut card, &edge, (at + i) as isize, y);
        }
    }
    over(&mut card, poster, x, y);
    card
}

/// The picture of an episode that isn't here: gray when it is missing, then blurred and dimmed.
pub fn gap_art(mut picture: Image, look: &GapLook) -> Image {
    if look.is_gray {
        for pixel in picture.data.as_chunks_mut::<4>().0 {
            let [b, g, r, _] = pixel.map(f32::from);
            let light = (0.2126 * r + 0.7152 * g + 0.0722 * b).round() as u8;
            pixel[..3].fill(light);
        }
    }
    blur(&mut picture, look.blur);
    dim(&mut picture, look.brightness);
    picture
}

/// Three box blurs, which together are close to a Gaussian of standard deviation `sigma`; edges repeat their pixel.
pub fn blur(image: &mut Image, sigma: f32) {
    if sigma < 0.5 || image.width == 0 || image.height == 0 {
        return;
    }
    for radius in box_radii(sigma) {
        box_pass(image, radius, true);
        box_pass(image, radius, false);
    }
}

/// The radii of three box blurs whose sum is a Gaussian of `sigma` (each box's variance is ((2r+1)² − 1) / 12).
fn box_radii(sigma: f32) -> [usize; 3] {
    let ideal = ((12.0 * sigma * sigma / 3.0) + 1.0).sqrt();
    let mut lower = ideal.floor() as usize;
    if lower.is_multiple_of(2) {
        lower = lower.saturating_sub(1);
    }
    let upper = lower + 2;
    let l = lower as f32;
    let m = ((12.0 * sigma * sigma - 3.0 * l * l - 12.0 * l - 9.0) / (-4.0 * l - 4.0)).round();
    let small = m.clamp(0.0, 3.0) as usize;
    let mut radii = [0; 3];
    for (i, radius) in radii.iter_mut().enumerate() {
        *radius = (if i < small { lower } else { upper } - 1) / 2;
    }
    radii
}

fn box_pass(image: &mut Image, radius: usize, across: bool) {
    let (lines, length) = if across {
        (image.height, image.width)
    } else {
        (image.width, image.height)
    };
    let at = |line: usize, i: usize| {
        if across {
            (line * image.width + i) * 4
        } else {
            (i * image.width + line) * 4
        }
    };
    let window = (2 * radius + 1) as u32;
    let mut line_copy = vec![0u8; length * 4];
    for line in 0..lines {
        for i in 0..length {
            line_copy[i * 4..i * 4 + 4].copy_from_slice(&image.data[at(line, i)..at(line, i) + 4]);
        }
        let pixel = |i: isize, c: usize| {
            u32::from(line_copy[i.clamp(0, length as isize - 1) as usize * 4 + c])
        };
        let mut sums = [0u32; 4];
        for (c, sum) in sums.iter_mut().enumerate() {
            for i in -(radius as isize)..=radius as isize {
                *sum += pixel(i, c);
            }
        }
        for i in 0..length {
            let to = at(line, i);
            for (c, sum) in sums.iter_mut().enumerate() {
                image.data[to + c] = ((*sum + window / 2) / window) as u8;
                *sum += pixel(i as isize + radius as isize + 1, c);
                *sum -= pixel(i as isize - radius as isize, c);
            }
        }
    }
}

/// Colours times `brightness`, made opaque: a dimmed background.
pub fn dim(image: &mut Image, brightness: f32) {
    darken(image, brightness);
    for pixel in image.data.as_chunks_mut::<4>().0 {
        pixel[3] = 255;
    }
}

/// Colours times `brightness` (at most 1), as opaque as they were.
fn darken(image: &mut Image, brightness: f32) {
    for pixel in image.data.as_chunks_mut::<4>().0 {
        for channel in &mut pixel[..3] {
            *channel = (f32::from(*channel) * brightness).round().min(255.0) as u8;
        }
    }
}

/// A black shadow of `image`'s shape, its alpha blurred by `sigma` and times `opacity`, grown on every side by the
/// returned padding.
pub fn shadow(image: &Image, sigma: f32, opacity: f32) -> (Image, usize) {
    let pad = (3.0 * sigma).ceil() as usize;
    let mut shade = Image::clear(image.width + 2 * pad, image.height + 2 * pad);
    for y in 0..image.height {
        for x in 0..image.width {
            let alpha = image.data[(y * image.width + x) * 4 + 3];
            shade.data[((y + pad) * shade.width + x + pad) * 4 + 3] = alpha;
        }
    }
    blur(&mut shade, sigma);
    for pixel in shade.data.as_chunks_mut::<4>().0 {
        pixel[3] = (f32::from(pixel[3]) * opacity).round() as u8;
        pixel[..3].fill(0);
    }
    (shade, pad)
}

/// `top` drawn over `bottom` with its top left at (`x`, `y`), clipped to `bottom` (premultiplied source-over).
pub fn over(bottom: &mut Image, top: &Image, x: isize, y: isize) {
    for row in 0..top.height {
        let to_y = y + row as isize;
        if to_y < 0 || to_y >= bottom.height as isize {
            continue;
        }
        for column in 0..top.width {
            let to_x = x + column as isize;
            if to_x < 0 || to_x >= bottom.width as isize {
                continue;
            }
            let from = (row * top.width + column) * 4;
            let to = (to_y as usize * bottom.width + to_x as usize) * 4;
            let keep = 255 - u32::from(top.data[from + 3]);
            for c in 0..4 {
                let under = (u32::from(bottom.data[to + c]) * keep + 127) / 255;
                bottom.data[to + c] = (u32::from(top.data[from + c]) + under).min(255) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filled(width: usize, height: usize, bgra: [u8; 4]) -> Image {
        Image {
            width,
            height,
            data: bgra.repeat(width * height),
        }
    }

    const LOOK: TitleArtLook = TitleArtLook {
        logo_box: (0.7, 0.6),
        blur: 16.0,
        brightness: 0.4,
        shadow_blur: 3.0,
        shadow_opacity: 0.5,
    };

    #[test]
    fn a_missing_episodes_picture_is_gray_and_dim() {
        let look = |is_gray| GapLook {
            blur: 0.0,
            brightness: 0.5,
            is_gray,
        };
        let green = || filled(8, 4, [0, 200, 0, 255]);
        assert_eq!(
            gap_art(green(), &look(false)),
            filled(8, 4, [0, 100, 0, 255])
        );
        // 200 of green alone is as light as a gray of 143.
        let gray = gap_art(green(), &look(true));
        let [b, g, r, a] = *gray.data.first_chunk::<4>().unwrap();
        assert_eq!((b, r, a), (g, g, 255));
        assert!((71..=72).contains(&g), "{g}");
    }

    #[test]
    fn blurring_a_flat_picture_keeps_it_flat() {
        let mut image = filled(40, 20, [10, 100, 200, 255]);
        blur(&mut image, 6.0);
        assert_eq!(image, filled(40, 20, [10, 100, 200, 255]));
    }

    #[test]
    fn the_three_boxes_have_the_gaussians_spread() {
        for sigma in [2.0f32, 6.0, 16.0, 32.0] {
            let variance: f32 = box_radii(sigma)
                .iter()
                .map(|&r| (((2 * r + 1) * (2 * r + 1)) as f32 - 1.0) / 12.0)
                .sum();
            assert!(
                (variance.sqrt() - sigma).abs() < 1.0,
                "sigma {sigma}: {}",
                variance.sqrt()
            );
        }
    }

    #[test]
    fn blur_spreads_an_edge_and_keeps_the_light() {
        let mut image = Image::clear(64, 1);
        for x in 32..64 {
            image.data[x * 4..x * 4 + 4].copy_from_slice(&[255; 4]);
        }
        blur(&mut image, 4.0);
        let red = |x: usize| image.data[x * 4 + 2];
        assert!(red(30) > 0 && red(33) < 255);
        assert!((0..63).all(|x| red(x) <= red(x + 1)));
        assert_eq!((red(0), red(63)), (0, 255));
    }

    #[test]
    fn the_background_is_dimmed_to_its_brightness() {
        let card = title_art(
            Some(filled(100, 50, [200, 200, 200, 255])),
            Some(&Image::clear(1, 1)),
            (100, 50),
            &LOOK,
        );
        assert_eq!(&card.data[..4], &[80, 80, 80, 255]);
    }

    #[test]
    fn the_logo_is_centred_under_a_soft_shadow_and_without_art_the_rest_is_clear() {
        let logo = filled(20, 10, [255, 255, 255, 255]);
        let card = title_art(None, Some(&logo), (100, 50), &LOOK);
        let px = |x: usize, y: usize| &card.data[(y * 100 + x) * 4..(y * 100 + x) * 4 + 4];
        // The logo covers (40..60, 20..30), opaque white.
        assert_eq!(px(40, 20), &[255; 4]);
        assert_eq!(px(59, 29), &[255; 4]);
        // Just outside it: the shadow, black and at most half opaque; far away: clear.
        let edge = px(38, 25);
        assert!(edge[3] > 0 && edge[3] <= 128 && edge[..3] == [0, 0, 0]);
        assert_eq!(px(0, 0), &[0; 4]);
        assert_eq!(logo_box(&LOOK, 100, 50), (70, 30));
    }

    #[test]
    fn without_a_logo_the_background_is_blurred_and_dimmed_alone() {
        let card = title_art(
            Some(filled(100, 50, [200, 200, 200, 255])),
            None,
            (100, 50),
            &LOOK,
        );
        assert!(card.data.chunks(4).all(|p| p == [80, 80, 80, 255]));
    }

    const POSTER: PosterLook = PosterLook {
        blur: 6.0,
        brightness: 0.55,
    };

    fn pixel(image: &Image, x: usize, y: usize) -> [u8; 4] {
        let at = (y * image.width + x) * 4;
        image.data[at..at + 4].try_into().unwrap()
    }

    /// `width` columns: the first and the last in their own colours, white between them.
    fn poster(width: usize, height: usize, first: [u8; 4], last: [u8; 4]) -> Image {
        let mut image = filled(width, height, [255; 4]);
        for y in 0..height {
            let row = y * width * 4;
            image.data[row..row + 4].copy_from_slice(&first);
            image.data[row + (width - 1) * 4..row + width * 4].copy_from_slice(&last);
        }
        image
    }

    #[test]
    fn a_whole_posters_sides_are_its_own_edges_dimmed_and_the_poster_stays_as_it_is() {
        // 11 pixels are left beside it: 5 and 6.
        let art = poster(9, 40, [200, 0, 0, 255], [0, 0, 100, 255]);
        let card = whole_poster(&art, (20, 40), &POSTER);
        assert_eq!((card.width, card.height), (20, 40));
        for y in 0..40 {
            for x in 0..20 {
                let expected = match x {
                    0..5 => [110, 0, 0, 255],
                    5..14 => pixel(&art, x - 5, y),
                    _ => [0, 0, 55, 255],
                };
                assert_eq!(pixel(&card, x, y), expected, "{x},{y}");
            }
        }
    }

    #[test]
    fn a_whole_posters_sides_are_blurred_along_their_height() {
        let mut art = filled(10, 60, [0, 0, 0, 255]);
        art.data[10 * 30 * 4..].fill(255);
        let card = whole_poster(&art, (40, 60), &POSTER);
        let column = |x: usize| (0..60).map(|y| pixel(&card, x, y)[0]).collect::<Vec<_>>();
        let side = column(0);
        assert!(side.is_sorted());
        assert_eq!((side[0], side[59]), (0, 140));
        assert!(side[27] > 0 && side[32] < 140);
        // Flat across, on both sides.
        assert!([7, 14, 25, 39].iter().all(|&x| column(x) == side));
    }

    #[test]
    fn a_poster_as_wide_as_the_card_has_no_sides_and_keeps_the_rest_clear() {
        let art = poster(20, 6, [200, 0, 0, 255], [0, 0, 100, 255]);
        let card = whole_poster(&art, (20, 10), &POSTER);
        let mut expected = Image::clear(20, 10);
        over(&mut expected, &art, 0, 2);
        assert_eq!(card, expected);
    }

    #[test]
    fn a_whole_poster_fits_any_card() {
        let one = filled(1, 3, [9, 8, 7, 255]);
        assert_eq!(whole_poster(&one, (1, 3), &POSTER), one);
        let card = whole_poster(&one, (2, 3), &POSTER);
        assert_eq!(pixel(&card, 0, 1), [9, 8, 7, 255]);
        assert_eq!(pixel(&card, 1, 1), [5, 4, 4, 255]);
        let nothing = whole_poster(&Image::clear(0, 0), (4, 4), &POSTER);
        assert_eq!(nothing, Image::clear(4, 4));
    }

    #[test]
    fn a_posters_clear_edge_leaves_its_side_clear() {
        let art = poster(4, 8, [0; 4], [100, 100, 100, 128]);
        let card = whole_poster(&art, (10, 8), &POSTER);
        assert_eq!(pixel(&card, 0, 4), [0; 4]);
        assert_eq!(pixel(&card, 3, 4), [0; 4]);
        assert_eq!(pixel(&card, 9, 4), [55, 55, 55, 128]);
    }

    #[test]
    fn half_clear_over_keeps_half_the_bottom() {
        let mut bottom = filled(1, 1, [0, 0, 200, 255]);
        over(&mut bottom, &filled(1, 1, [50, 50, 50, 128]), 0, 0);
        assert_eq!(bottom.data, vec![50, 50, 50 + 100, 255]);
    }
}
