//! Card art made from other art (ui-components.md "Wide card art", ui-pages.md B.2 item 6): a title's logo centred over
//! its wide art (or poster) blurred and dimmed, the logo under a soft shadow. Pixels are premultiplied BGRA rows.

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
    for pixel in image.data.as_chunks_mut::<4>().0 {
        for channel in &mut pixel[..3] {
            *channel = (f32::from(*channel) * brightness).round().min(255.0) as u8;
        }
        pixel[3] = 255;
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

    #[test]
    fn half_clear_over_keeps_half_the_bottom() {
        let mut bottom = filled(1, 1, [0, 0, 200, 255]);
        over(&mut bottom, &filled(1, 1, [50, 50, 50, 128]), 0, 0);
        assert_eq!(bottom.data, vec![50, 50, 50 + 100, 255]);
    }
}
