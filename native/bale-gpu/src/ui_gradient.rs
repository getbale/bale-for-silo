//! The C ABI for the shared CPU renderer used by XAML's gradient bitmaps.
use bale_gradient::Gradient;

/// Render straight BGRA8 into the supplied pixel buffer.
///
/// # Safety
/// The input ramps and output buffer must satisfy [bale_gradient::render_raw].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_ui_gradient_render(
    width: u32,
    height: u32,
    mode: u32,
    top: *const Gradient,
    under: *const Gradient,
    destination: *mut u8,
    len: usize,
) -> u32 {
    // SAFETY: the caller supplies valid input and output pointers.
    unsafe { bale_gradient::render_raw(width, height, mode, top, under, destination, len) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bale_gradient::Stop;

    #[test]
    fn wash_matches_the_original_export_byte_for_byte() {
        let stops = [
            Stop {
                offset: 0.,
                bgra: [23., 75., 98., 255.],
            },
            Stop {
                offset: 1.,
                bgra: [23., 75., 98., 46.],
            },
        ];
        let base = [Stop {
            offset: 0.,
            bgra: [16., 13., 12., 255.],
        }];
        let top = Gradient {
            start: [1., 0.],
            end: [0., 1.],
            stops: stops.as_ptr(),
            count: stops.len(),
        };
        let under = Gradient {
            start: [0., 0.],
            end: [0., 1.],
            stops: base.as_ptr(),
            count: base.len(),
        };
        let mut pixels = [0; 24];
        // SAFETY: the descriptors refer to the live arrays above, and pixels holds 3 by 2 BGRA samples.
        assert_eq!(
            // SAFETY: test: the gradient descriptors and their stop arrays are locals that outlive the call, and
            // `pixels` holds exactly 3 x 2 BGRA samples, the length passed.
            unsafe {
                bale_ui_gradient_render(3, 2, 1, &top, &under, pixels.as_mut_ptr(), pixels.len())
            },
            1
        );
        assert_eq!(
            pixels,
            [
                19, 47, 59, 255, 21, 56, 72, 255, 22, 64, 83, 255, 19, 35, 42, 255, 19, 43, 54,
                255, 20, 51, 65, 255,
            ]
        );
    }
}
