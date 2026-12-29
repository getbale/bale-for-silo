//! The pages' round gradient as pixels. It mixes colours in encoded sRGB, then uses the video stage's R2 threshold to
//! quantize once into straight BGRA8.

/// rav1g's R2 lattice in 32-bit fixed point (display_pass.hlsl `R2_X`, `R2_Y`): round(2^32 / g) and
/// round(2^32 / g^2) for the plastic number g = 1.3247..., the real root of g^3 = g + 1.
pub const R2_X: u32 = 0xc13f_a9a9;
pub const R2_Y: u32 = 0x91e1_0da6;
/// The R2 level (0..256) at sample (x, y): the top 8 bits of `x * R2_X + y * R2_Y` mod 2^32, i.e.
/// frac(x / g + y / g^2) in 8 bits (M. Roberts, "The unreasonable effectiveness of quasirandom
/// sequences", 2018).
pub fn r2_level(x: u32, y: u32) -> u32 {
    x.wrapping_mul(R2_X).wrapping_add(y.wrapping_mul(R2_Y)) >> 24
}
/// rav1g's display-pass threshold at sample (x, y): (level + 1/2) / 256, in (0, 1) with mean 1/2.
/// Exact in f32 (an odd multiple of 1/512), as the shader's `r2_threshold`. Luma takes it at its
/// pixel, Cb at its chroma sample, Cr at the transposed sample.
pub fn r2_threshold(x: u32, y: u32) -> f32 {
    (r2_level(x, y) as f32 + 0.5) / 256.0
}

#[derive(Clone, Copy)]
pub struct Stop {
    pub offset: f32,
    pub bgra: [f32; 4], // levels in [0, 255]; alpha is coverage
}

fn valid_stops(stops: &[Stop]) -> bool {
    !stops
        .windows(2)
        .any(|pair| pair[0].offset >= pair[1].offset)
        && stops.iter().all(|s| {
            (0.0..=1.0).contains(&s.offset) && s.bgra.iter().all(|c| (0.0..=255.0).contains(c))
        })
}

fn sample_stops(stops: &[Stop], t: f32) -> [f32; 4] {
    let mut left = &stops[0];
    for right in &stops[1..] {
        if t <= right.offset {
            let fraction = ((t - left.offset) / (right.offset - left.offset)).max(0.0);
            return std::array::from_fn(|c| {
                left.bgra[c] + fraction * (right.bgra[c] - left.bgra[c])
            });
        }
        left = right;
    }
    left.bgra
}

/// Colours by the distance from a centre, scaled by positive semi-axes; both are parts of the picture's size.
struct Ellipse<'a> {
    center: [f32; 2],
    radius: [f32; 2],
    stops: &'a [Stop],
}

impl<'a> Ellipse<'a> {
    fn new(center: [f32; 2], radius: [f32; 2], stops: &'a [Stop]) -> Option<Self> {
        let is_valid = center.iter().all(|each| each.is_finite())
            && radius.iter().all(|each| each.is_finite() && *each > 0.0)
            && (1..=16).contains(&stops.len())
            && valid_stops(stops);
        is_valid.then_some(Self {
            center,
            radius,
            stops,
        })
    }

    fn sample(&self, x: f32, y: f32) -> [f32; 4] {
        let dx = (x - self.center[0]) / self.radius[0];
        let dy = (y - self.center[1]) / self.radius[1];
        sample_stops(self.stops, dx.hypot(dy))
    }
}

/// Render an elliptical gradient into a tightly packed BGRA8 buffer. The centre and the semi-axes are parts of the
/// picture's size. False: the input is invalid.
pub fn render_radial(
    (width, height): (u32, u32),
    center: [f32; 2],
    radius: [f32; 2],
    stops: &[Stop],
    pixels: &mut [u8],
) -> bool {
    let is_sized = (1..=960).contains(&width)
        && (1..=540).contains(&height)
        && pixels.len() == (width * height * 4) as usize;
    let Some(ellipse) = Ellipse::new(center, radius, stops).filter(|_| is_sized) else {
        return false;
    };
    let step_x = 1.0 / width as f32;
    let step_y = 1.0 / height as f32;
    for (y, row) in pixels.chunks_exact_mut(width as usize * 4).enumerate() {
        let v = (y as f32 + 0.5) * step_y;
        for (x, pixel) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let u = (x as f32 + 0.5) * step_x;
            let threshold = r2_threshold(x as u32, y as u32);
            let color = ellipse.sample(u, v);
            // Use the same threshold in all channels to avoid tinting neutral gradients.
            for (sample, value) in pixel.iter_mut().zip(color) {
                *sample = (value + threshold) as u8;
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stop(offset: f32, bgra: [f32; 4]) -> Stop {
        Stop { offset, bgra }
    }

    #[test]
    fn an_ellipse_mixes_its_colours_in_encoded_srgb() {
        let stops = [
            stop(0.25, [4., 12., 21., 255.]),
            stop(0.75, [8., 24., 27., 255.]),
        ];
        let ellipse = Ellipse::new([0.25, 0.40], [0.50, 0.25], &stops).unwrap();
        assert_eq!(ellipse.sample(0.25, 0.40), stops[0].bgra);
        // Halfway along the wide semi-axis, and beyond the ellipse.
        assert_eq!(ellipse.sample(0.50, 0.40), [6., 18., 24., 255.]);
        assert_eq!(ellipse.sample(0.90, 0.0), stops[1].bgra);
    }

    #[test]
    fn invalid_input_is_refused() {
        let stops = [
            stop(0., [72., 58., 27., 255.]),
            stop(0.7, [16., 13., 12., 255.]),
        ];
        let (center, radius, size) = ([0.3, 0.1], [1.2, 0.9], (48, 27));
        let mut picture = vec![0; 48 * 27 * 4];
        assert!(render_radial(size, center, radius, &stops, &mut picture));
        assert!(!render_radial((0, 27), center, radius, &stops, &mut []));
        assert!(!render_radial(size, center, radius, &stops, &mut [0; 4]));
        assert!(!render_radial(size, center, radius, &[], &mut picture));
        for radius in [[0., 1.], [0.4, -0.1], [f32::INFINITY, 1.]] {
            assert!(!render_radial(size, center, radius, &stops, &mut picture));
        }
        let center = [f32::NAN, 0.4];
        assert!(!render_radial(size, center, radius, &stops, &mut picture));
    }

    #[test]
    fn dithering_stays_within_one_level_without_shifting_dark_ramps() {
        let stops = [
            stop(0., [4.41, 9.2, 18.5, 250.]),
            stop(0.45, [4.9, 10.4, 18.9, 127.5]),
            stop(1., [5.33, 12.15, 20.7, 0.]),
        ];
        let (center, radius, (width, height)) = ([0.24, 0.39], [0.62, 0.9], (480, 270));
        let ellipse = Ellipse::new(center, radius, &stops).unwrap();
        let mut pixels = vec![0; (width * height * 4) as usize];
        let size = (width, height);
        assert!(render_radial(size, center, radius, &stops, &mut pixels));
        let mut sums = [0.0; 4];
        for (i, sample) in pixels.as_chunks::<4>().0.iter().enumerate() {
            let x = ((i % width as usize) as f32 + 0.5) / width as f32;
            let y = ((i / width as usize) as f32 + 0.5) / height as f32;
            let exact = ellipse.sample(x, y);
            for c in 0..4 {
                let error = f32::from(sample[c]) - exact[c];
                assert!(error.abs() <= 1.0, "pixel {i} channel {c}: {error}");
                sums[c] += f64::from(error);
            }
        }
        for sum in sums {
            assert!((sum / f64::from(width * height)).abs() < 0.003);
        }
    }
}
