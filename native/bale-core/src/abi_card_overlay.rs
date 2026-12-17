//! Allocation-free C ABI for `CardOverlayMetrics` and `CardOverlayColor` (docs/rust-port.md, slice 14).

use crate::card_overlay::{
    CardOverlayColor, CardOverlayMetrics, CardOverlayPreset, MeasureStyleInput, StyleShape,
};

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct NativeCardOverlayColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl From<CardOverlayColor> for NativeCardOverlayColor {
    fn from(c: CardOverlayColor) -> Self {
        Self {
            r: c.r,
            g: c.g,
            b: c.b,
            a: c.a,
        }
    }
}

impl From<NativeCardOverlayColor> for CardOverlayColor {
    fn from(c: NativeCardOverlayColor) -> Self {
        Self::new(c.r, c.g, c.b, c.a)
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NativeCardOverlayStyle {
    pub size: f64,
    pub border_width: f64,
    pub weight: i32,
    pub shape: i32,
    pub background: NativeCardOverlayColor,
    pub has_size: u8,
    pub has_background: u8,
    pub has_border_width: u8,
    pub has_weight: u8,
    pub has_uppercase: u8,
    pub uppercase: u8,
    pub has_shadow: u8,
    pub shadow: u8,
    pub _pad: [u8; 4],
}

impl NativeCardOverlayStyle {
    fn to_input(self) -> MeasureStyleInput {
        MeasureStyleInput {
            size: (self.has_size != 0).then_some(self.size),
            shape: StyleShape::from_i32(self.shape),
            background: (self.has_background != 0).then_some(self.background.into()),
            border_width: (self.has_border_width != 0).then_some(self.border_width),
            weight: (self.has_weight != 0).then_some(self.weight),
            uppercase: (self.has_uppercase != 0).then_some(self.uppercase != 0),
            shadow: (self.has_shadow != 0).then_some(self.shadow != 0),
        }
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NativeCardOverlayMetrics {
    pub scale: f64,
    pub font_size: f64,
    pub padding_inline: f64,
    pub padding_block: f64,
    pub border: f64,
    pub radius: f64,
    pub stack_gap: f64,
    pub icon_size: f64,
    pub icon_gap: f64,
    pub weight: i32,
    pub tracking: i32,
    pub uppercase: u8,
    pub box_shadow: u8,
    pub text_shadow: u8,
    pub _pad: [u8; 5],
}

impl From<CardOverlayMetrics> for NativeCardOverlayMetrics {
    fn from(m: CardOverlayMetrics) -> Self {
        Self {
            scale: m.scale,
            font_size: m.font_size,
            padding_inline: m.padding_inline,
            padding_block: m.padding_block,
            border: m.border,
            radius: m.radius,
            stack_gap: m.stack_gap,
            icon_size: m.icon_size,
            icon_gap: m.icon_gap,
            weight: m.weight,
            tracking: m.tracking,
            uppercase: u8::from(m.uppercase),
            box_shadow: u8::from(m.box_shadow),
            text_shadow: u8::from(m.text_shadow),
            _pad: [0; 5],
        }
    }
}

/// Measures card-relative overlay metrics. `style` may be null.
///
/// # Safety
///
/// When non-null, `style` must point to a valid `NativeCardOverlayStyle`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_card_overlay_metrics_measure(
    preset: i32,
    style: *const NativeCardOverlayStyle,
    card_width: f64,
    wide: u8,
    reference_poster_width: f64,
    raster_scale: f64,
) -> NativeCardOverlayMetrics {
    let style_input = if style.is_null() {
        None
    } else {
        // SAFETY: caller guarantees non-null `style` is valid for reads.
        Some(unsafe { *style }.to_input())
    };
    CardOverlayMetrics::measure(
        CardOverlayPreset::from_i32(preset),
        style_input,
        card_width,
        wide != 0,
        reference_poster_width,
        raster_scale,
    )
    .into()
}

/// Parses a `#RRGGBB` or `#RRGGBBAA` color from UTF-16 code units.
/// Returns 1 on success and writes `*out_color`; returns 0 otherwise.
///
/// # Safety
///
/// When `length > 0`, `chars` must point to `length` readable UTF-16 code units.
/// `out_color` must be valid for writes when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_card_overlay_color_parse(
    chars: *const u16,
    length: i32,
    out_color: *mut NativeCardOverlayColor,
) -> u8 {
    if chars.is_null() || length < 0 || out_color.is_null() {
        return 0;
    }
    // SAFETY: caller guarantees `chars` points to `length` readable UTF-16 code units.
    let slice = unsafe { std::slice::from_raw_parts(chars, length as usize) };
    let Some(color) = CardOverlayColor::parse_utf16(slice) else {
        return 0;
    };
    // SAFETY: checked non-null above; caller guarantees valid write target.
    unsafe {
        *out_color = color.into();
    }
    1
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_card_overlay_color_tint(
    source: NativeCardOverlayColor,
    accent: NativeCardOverlayColor,
    share: f64,
) -> NativeCardOverlayColor {
    CardOverlayColor::from(source)
        .tint(accent.into(), share)
        .into()
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_card_overlay_color_contrast(
    left: NativeCardOverlayColor,
    right: NativeCardOverlayColor,
) -> f64 {
    CardOverlayColor::from(left).contrast(right.into())
}

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_card_overlay_color_readable_text(
    color: NativeCardOverlayColor,
) -> NativeCardOverlayColor {
    CardOverlayColor::from(color).readable_text().into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abi_struct_sizes_match_layout() {
        assert_eq!(std::mem::size_of::<NativeCardOverlayColor>(), 4);
        assert_eq!(std::mem::size_of::<NativeCardOverlayStyle>(), 40);
        assert_eq!(std::mem::size_of::<NativeCardOverlayMetrics>(), 88);
    }

    #[test]
    fn abi_measure_and_color_roundtrip() {
        // SAFETY: test: a null style pointer is allowed (defaults), and the rest are plain numbers.
        let m = unsafe {
            bale_core_card_overlay_metrics_measure(
                CardOverlayPreset::Classic as i32,
                std::ptr::null(),
                185.0,
                0,
                92.5,
                1.0,
            )
        };
        assert_eq!(m.scale, 1.0);
        assert_eq!(m.font_size, 10.0);

        let hex: Vec<u16> = "#112233".encode_utf16().collect();
        let mut parsed = NativeCardOverlayColor::default();
        // SAFETY: test: `hex` outlives the call and its length is passed with it; `parsed` is a writable local.
        let ok = unsafe {
            bale_core_card_overlay_color_parse(hex.as_ptr(), hex.len() as i32, &mut parsed)
        };
        assert_eq!(ok, 1);
        assert_eq!(
            parsed,
            NativeCardOverlayColor {
                r: 0x11,
                g: 0x22,
                b: 0x33,
                a: 0xff,
            }
        );
    }
}
