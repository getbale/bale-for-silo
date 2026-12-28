//! Static UI washes and alpha masks. Interpolate and composite in encoded sRGB, then
//! use the video stage's R2 threshold to quantize once into straight BGRA8.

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

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Stop {
    pub offset: f32,
    pub bgra: [f32; 4], // levels in [0, 255]; alpha is coverage
}

#[repr(C)]
pub struct Gradient {
    pub start: [f32; 2],
    pub end: [f32; 2],
    pub stops: *const Stop,
    pub count: usize,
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

enum Ramp<'a> {
    Linear {
        // Projection onto the gradient axis in relative bounding-box coordinates.
        axis: [f32; 2],
        origin: f32,
        stops: &'a [Stop],
    },
    Radial {
        // Elliptical distance from center (start) scaled by positive semi-axes (end).
        center: [f32; 2],
        radius: [f32; 2],
        stops: &'a [Stop],
    },
}

impl<'a> Ramp<'a> {
    fn new(start: [f32; 2], end: [f32; 2], stops: &'a [Stop]) -> Option<Self> {
        let dx = end[0] - start[0];
        let dy = end[1] - start[1];
        let length_squared = dx * dx + dy * dy;
        if !length_squared.is_finite() || length_squared <= 0.0 || !valid_stops(stops) {
            return None;
        }
        let axis = [dx / length_squared, dy / length_squared];
        let origin = -(start[0] * axis[0] + start[1] * axis[1]);
        Some(Self::Linear {
            axis,
            origin,
            stops,
        })
    }

    fn new_radial(center: [f32; 2], radius: [f32; 2], stops: &'a [Stop]) -> Option<Self> {
        if !center[0].is_finite()
            || !center[1].is_finite()
            || !radius[0].is_finite()
            || !radius[1].is_finite()
            || radius[0] <= 0.0
            || radius[1] <= 0.0
            || !valid_stops(stops)
        {
            return None;
        }
        Some(Self::Radial {
            center,
            radius,
            stops,
        })
    }

    fn sample(&self, x: f32, y: f32) -> [f32; 4] {
        match *self {
            Self::Linear {
                axis,
                origin,
                stops,
            } => sample_stops(stops, origin + axis[0] * x + axis[1] * y),
            Self::Radial {
                center,
                radius,
                stops,
            } => {
                let dx = (x - center[0]) / radius[0];
                let dy = (y - center[1]) / radius[1];
                sample_stops(stops, dx.hypot(dy))
            }
        }
    }
}

#[derive(Clone, Copy)]
enum Output {
    Gradient,
    Opaque,
    Mask,
}

impl Output {
    fn sample(self, ramp: &Ramp<'_>, under: Option<&Ramp<'_>>, x: f32, y: f32) -> [f32; 4] {
        let top = ramp.sample(x, y);
        match self {
            Self::Gradient => top,
            Self::Opaque => {
                let bottom = under.map_or([0.0; 4], |r| r.sample(x, y));
                let coverage = top[3] / 255.0;
                let remaining = (1.0 - coverage) * bottom[3] / 255.0;
                [
                    top[0] * coverage + bottom[0] * remaining,
                    top[1] * coverage + bottom[1] * remaining,
                    top[2] * coverage + bottom[2] * remaining,
                    255.0,
                ]
            }
            Self::Mask => {
                let vertical = under.map_or(255.0, |r| r.sample(x, y)[3]);
                [255.0, 255.0, 255.0, top[3] * vertical / 255.0]
            }
        }
    }
}

/// Render straight BGRA8 into a tightly packed caller buffer. The mode is 0 for a single
/// gradient, 1 for a wash over an optional second gradient and black, 2 for an alpha
/// mask made from the product of two linear fades, or 3 for an alpha mask made from an
/// elliptical radial fade (`top.start` = center, `top.end` = semi-axes) multiplied by an
/// optional linear fade (`under`). Returns 1 on success and 0 for invalid input.
///
/// # Safety
/// `top` and non-null `under`, including their stop arrays, must be valid for reads.
/// `destination` must reference `len` writable bytes that do not alias the input.
pub unsafe fn render_raw(
    width: u32,
    height: u32,
    mode: u32,
    top: *const Gradient,
    under: *const Gradient,
    destination: *mut u8,
    len: usize,
) -> u32 {
    if destination.is_null()
        || !(1..=960).contains(&width)
        || !(1..=540).contains(&height)
        || len != (width * height * 4) as usize
    {
        return 0;
    }
    let (mode, radial_top) = match mode {
        0 => (Output::Gradient, false),
        1 => (Output::Opaque, false),
        2 => (Output::Mask, false),
        3 => (Output::Mask, true),
        _ => return 0,
    };
    let read = |raw: &'_ Gradient, radial: bool| {
        if raw.stops.is_null() || !(1..=16).contains(&raw.count) {
            return None;
        }
        // SAFETY: `stops` is non-null and `count` is 1..=16 (checked just above); the caller of render_raw guarantees
        // the stop array is readable for `count` entries (# Safety).
        let stops = unsafe { std::slice::from_raw_parts(raw.stops, raw.count) };
        if radial {
            Ramp::new_radial(raw.start, raw.end, stops)
        } else {
            Ramp::new(raw.start, raw.end, stops)
        }
    };
    // SAFETY: the caller guarantees `top` is valid for reads (# Safety on render_raw); as_ref() also turns null into
    // None.
    let Some(top) = (unsafe { top.as_ref() }).and_then(|raw| read(raw, radial_top)) else {
        return 0;
    };
    // SAFETY: the caller guarantees a non-null `under` is valid for reads (# Safety on render_raw); null means no
    // second gradient.
    let under = if let Some(raw) = unsafe { under.as_ref() } {
        let Some(under) = read(raw, false) else {
            return 0;
        };
        Some(under)
    } else {
        None
    };
    // SAFETY: `destination` is non-null and `len` equals width*height*4 (checked at the top); the caller guarantees
    // `len` writable bytes that do not alias the gradient inputs read above.
    let pixels = unsafe { std::slice::from_raw_parts_mut(destination, len) };
    render(width, height, mode, &top, under.as_ref(), pixels);
    1
}

/// Render a gradient over a second ramp, or multiply two ramps to form an alpha mask.
pub fn render_pair(
    size: (u32, u32),
    mask: bool,
    top: ([f32; 2], [f32; 2], &[Stop]),
    under: ([f32; 2], [f32; 2], &[Stop]),
    pixels: &mut [u8],
) -> bool {
    let raw = |(start, end, stops): ([f32; 2], [f32; 2], &[Stop])| Gradient {
        start,
        end,
        stops: stops.as_ptr(),
        count: stops.len(),
    };
    // SAFETY: both stop slices and pixels live for this call.
    unsafe {
        render_raw(
            size.0,
            size.1,
            if mask { 2 } else { 1 },
            &raw(top),
            &raw(under),
            pixels.as_mut_ptr(),
            pixels.len(),
        ) == 1
    }
}

/// Render an opaque elliptical gradient into a tightly packed BGRA8 buffer. The centre and the semi-axes are parts of
/// the picture's size. False: the input is invalid.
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
    let ramp = Ramp::new_radial(center, radius, stops);
    let Some(ramp) = ramp.filter(|_| is_sized && (1..=16).contains(&stops.len())) else {
        return false;
    };
    render(width, height, Output::Gradient, &ramp, None, pixels);
    true
}

fn render(
    width: u32,
    height: u32,
    mode: Output,
    top: &Ramp<'_>,
    under: Option<&Ramp<'_>>,
    pixels: &mut [u8],
) {
    let step_x = 1.0 / width as f32;
    let step_y = 1.0 / height as f32;
    for (y, row) in pixels.chunks_exact_mut(width as usize * 4).enumerate() {
        let v = (y as f32 + 0.5) * step_y;
        for (x, pixel) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let u = (x as f32 + 0.5) * step_x;
            let threshold = r2_threshold(x as u32, y as u32);
            let color = mode.sample(top, under, u, v);
            // Use the same threshold in all channels to avoid tinting neutral gradients.
            for (sample, value) in pixel.iter_mut().zip(color) {
                *sample = (value + threshold) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stop(offset: f32, bgra: [f32; 4]) -> Stop {
        Stop { offset, bgra }
    }

    #[test]
    fn projects_diagonal_and_interpolates_in_encoded_srgb() {
        let stops = [
            stop(0.25, [4., 12., 21., 255.]),
            stop(0.75, [8., 24., 27., 255.]),
        ];
        let ramp = Ramp::new([1., 0.], [0., 1.], &stops).unwrap();
        assert_eq!(ramp.sample(1., 0.), stops[0].bgra);
        assert_eq!(ramp.sample(0., 1.), stops[1].bgra);
        assert_eq!(ramp.sample(0.8, 0.8), [6., 18., 24., 255.]);
        assert_eq!(ramp.sample(0.5, 0.), stops[0].bgra);
    }

    #[test]
    fn an_opaque_ellipse_has_the_levels_of_a_mask_for_each_channel() {
        let colors = [[72., 58., 27., 255.], [16., 13., 12., 255.]];
        let stops = [stop(0., colors[0]), stop(0.7, colors[1])];
        let (center, radius, size) = ([0.3, 0.1], [1.2, 0.9], (48, 27));
        let len = (size.0 * size.1 * 4) as usize;
        let mut picture = vec![0; len];
        assert!(render_radial(size, center, radius, &stops, &mut picture));
        for channel in 0..4 {
            let of = |color: [f32; 4]| [0., 0., 0., color[channel]];
            let fade = [stop(0., of(colors[0])), stop(0.7, of(colors[1]))];
            let ramp = Gradient {
                start: center,
                end: radius,
                stops: fade.as_ptr(),
                count: fade.len(),
            };
            let mut mask = vec![0; len];
            // SAFETY: the stops and the buffer live for this call, and the buffer has the size that is said.
            let done = unsafe {
                let (top, none) = (&raw const ramp, std::ptr::null());
                render_raw(size.0, size.1, 3, top, none, mask.as_mut_ptr(), len)
            };
            assert_eq!(done, 1);
            let levels = |pixels: &[u8], at: usize| -> Vec<u8> {
                pixels.iter().skip(at).step_by(4).copied().collect()
            };
            assert_eq!(levels(&picture, channel), levels(&mask, 3));
        }
        assert!(!render_radial((0, 27), center, radius, &stops, &mut []));
        assert!(!render_radial(size, center, [0., 1.], &stops, &mut picture));
        assert!(!render_radial(size, center, radius, &[], &mut picture));
    }

    #[test]
    fn composites_washes_and_multiplies_mask_coverage_before_quantizing() {
        let fade = [
            stop(0., [10., 30., 100., 255.]),
            stop(1., [10., 30., 100., 0.]),
        ];
        let base = [stop(0., [40., 60., 80., 127.5])];
        let top = Ramp::new([0., 0.], [1., 0.], &fade).unwrap();
        let under = Ramp::new([0., 0.], [0., 1.], &base).unwrap();
        assert_eq!(
            Output::Opaque.sample(&top, Some(&under), 0.5, 0.5),
            [15., 30., 70., 255.]
        );
        assert_eq!(
            Output::Mask.sample(&top, Some(&under), 0.5, 0.5),
            [255., 255., 255., 63.75]
        );
    }

    #[test]
    fn dithering_stays_within_one_level_without_shifting_dark_ramps_or_mask_alpha() {
        let stops = [
            stop(0., [4.41, 9.2, 18.5, 250.]),
            stop(0.45, [4.9, 10.4, 18.9, 127.5]),
            stop(1., [5.33, 12.15, 20.7, 0.]),
        ];
        let ramp = Ramp::new([1., 0.], [0., 1.], &stops).unwrap();
        let width = 480;
        let height = 270;
        let mut pixels = vec![0; (width * height * 4) as usize];
        for mode in [Output::Gradient, Output::Opaque, Output::Mask] {
            render(width, height, mode, &ramp, Some(&ramp), &mut pixels);
            let mut sums = [0.0; 4];
            for (i, sample) in pixels.as_chunks::<4>().0.iter().enumerate() {
                let x = ((i % width as usize) as f32 + 0.5) / width as f32;
                let y = ((i / width as usize) as f32 + 0.5) / height as f32;
                let exact = mode.sample(&ramp, Some(&ramp), x, y);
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

    #[test]
    fn radial_mask_samples_ellipse_and_multiplies_linear_bottom_fade() {
        let ellipse = [
            stop(0.0, [255., 255., 255., 0.]),
            stop(0.5, [255., 255., 255., 127.5]),
            stop(1.0, [255., 255., 255., 255.]),
        ];
        let bottom = [
            stop(0.0, [255., 255., 255., 255.]),
            stop(1.0, [255., 255., 255., 0.]),
        ];
        let radial = Ramp::new_radial([0.25, 0.40], [0.50, 0.25], &ellipse).unwrap();
        let vertical = Ramp::new([0., 0.], [0., 1.], &bottom).unwrap();

        // Center of ellipse is fully transparent (full Wash behind hero text).
        assert_eq!(
            Output::Mask.sample(&radial, Some(&vertical), 0.25, 0.40)[3],
            0.0
        );
        // Halfway along +x semi-axis (t = 0.5, y = 0.4 -> bottom = 0.6): 127.5 * 0.6 = 76.5.
        assert!((Output::Mask.sample(&radial, Some(&vertical), 0.50, 0.40)[3] - 76.5).abs() < 1e-4);
        // Outside ellipse (t > 1) at top edge (y = 0 -> bottom = 1): full artwork (255).
        assert_eq!(
            Output::Mask.sample(&radial, Some(&vertical), 0.90, 0.0)[3],
            255.0
        );
        // Invalid non-positive or non-finite radii are rejected.
        assert!(Ramp::new_radial([0.2, 0.4], [0.0, 0.4], &ellipse).is_none());
        assert!(Ramp::new_radial([0.2, 0.4], [0.4, -0.1], &ellipse).is_none());
        assert!(Ramp::new_radial([f32::NAN, 0.4], [0.4, 0.4], &ellipse).is_none());
    }

    #[test]
    fn radial_mask_c_api_dithers_within_one_level() {
        let ellipse = [
            stop(0.0, [255., 255., 255., 0.]),
            stop(0.45, [255., 255., 255., 15.]),
            stop(0.68, [255., 255., 255., 61.]),
            stop(0.86, [255., 255., 255., 166.]),
            stop(1.0, [255., 255., 255., 255.]),
        ];
        let bottom = [
            stop(0.266, [255., 255., 255., 255.]),
            stop(0.364, [255., 255., 255., 224.]),
            stop(0.476, [255., 255., 255., 148.]),
            stop(0.630, [255., 255., 255., 0.]),
        ];
        let top_raw = Gradient {
            start: [0.24, 0.39],
            end: [0.62, 0.39],
            stops: ellipse.as_ptr(),
            count: ellipse.len(),
        };
        let under_raw = Gradient {
            start: [0.0, 0.0],
            end: [0.0, 1.0],
            stops: bottom.as_ptr(),
            count: bottom.len(),
        };
        let width = 320;
        let height = 180;
        let mut pixels = vec![0u8; (width * height * 4) as usize];
        // SAFETY: test: both gradients and their stop arrays are locals that outlive the call, and `pixels` is a
        // separate Vec of exactly width*height*4 bytes.
        let ok = unsafe {
            render_raw(
                width,
                height,
                3,
                &top_raw,
                &under_raw,
                pixels.as_mut_ptr(),
                pixels.len(),
            )
        };
        assert_eq!(ok, 1);

        let radial = Ramp::new_radial(top_raw.start, top_raw.end, &ellipse).unwrap();
        let vertical = Ramp::new(under_raw.start, under_raw.end, &bottom).unwrap();
        let mut alpha_err_sum = 0.0f64;
        for (i, sample) in pixels.as_chunks::<4>().0.iter().enumerate() {
            assert_eq!(&sample[..3], &[255, 255, 255]);
            let x = ((i % width as usize) as f32 + 0.5) / width as f32;
            let y = ((i / width as usize) as f32 + 0.5) / height as f32;
            let exact = Output::Mask.sample(&radial, Some(&vertical), x, y)[3];
            let err = f32::from(sample[3]) - exact;
            assert!(err.abs() <= 1.0, "pixel {i}: {err}");
            alpha_err_sum += f64::from(err);
        }
        assert!((alpha_err_sum / f64::from(width * height)).abs() < 0.003);
    }
}
