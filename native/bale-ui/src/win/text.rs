//! Text layout with DirectWrite in physical pixels: Inter and Inter Tight from the package, and the system's own
//! fonts for the scripts they lack (a text format with a private collection still falls back to the system's).

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;

use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_AXIS_TAG, DWRITE_FONT_AXIS_VALUE,
    DWRITE_FONT_FAMILY_MODEL_TYPOGRAPHIC, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_ITALIC,
    DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT, DWRITE_LINE_SPACING_METHOD_UNIFORM,
    DWRITE_PARAGRAPH_ALIGNMENT_NEAR, DWRITE_READING_DIRECTION_RIGHT_TO_LEFT,
    DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TEXT_METRICS,
    DWRITE_TEXT_RANGE, DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER,
    DWRITE_WORD_WRAPPING_NO_WRAP, DWRITE_WORD_WRAPPING_WRAP, DWriteCreateFactory, IDWriteFactory5,
    IDWriteFactory6, IDWriteFontCollection, IDWriteFontCollection1, IDWriteFontFace5,
    IDWriteTextFormat, IDWriteTextFormat3, IDWriteTextLayout, IDWriteTextLayout1,
};
use windows_core::{HSTRING, Interface, Result, h};

use crate::edit::right_to_left;
use crate::log;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Font<F = &'static str> {
    Regular,
    Italic,
    /// Inter at 500 (InterVariable's Medium instance): a settings row's label at rest.
    Medium,
    Semibold,
    Bold,
    Black,
    /// Inter Tight Black: a hero title without logo art.
    Title,
    /// A system font family at a weight: the caption sample in Settings (Arial, Times New Roman, Courier New).
    System(F, u16),
    /// Plus Jakarta Sans at a weight: card badges (ui-tokens §2.3 rule 5). Inter where the package lacks the font.
    Badge(u16),
}

/// A piece of text to draw; sizes in physical pixels.
#[derive(Clone, Copy, Debug)]
pub struct Text<'a> {
    pub text: &'a str,
    pub font: Font<&'a str>,
    pub size: f32,
    pub line: f32,
    pub color: u32,
    /// The widest it may be; longer text ends in an ellipsis on its last line.
    pub max_width: f32,
    pub max_lines: u32,
    /// Extra space after each character.
    pub spacing: f32,
}

struct Family {
    collection: IDWriteFontCollection,
    name: HSTRING,
    /// The variable axes DirectWrite exposes on the family's regular face (0: only named instances).
    axes: u32,
}

#[derive(PartialEq, Eq, Hash)]
struct FormatKey {
    font: Font<String>,
    size: u32,
    line: u32,
    wraps: bool,
    right_to_left: bool,
    /// Inter's optical size in hundredths (0 for the other fonts).
    opsz: u32,
}

/// More than the longest field text takes.
const WIDEST: f32 = 16384.0;

pub struct TextEngine {
    factory: IDWriteFactory5,
    inter: Family,
    tight: Family,
    badge: Option<Family>,
    /// The system's fonts, for [`Font::System`].
    system: IDWriteFontCollection,
    formats: RefCell<HashMap<FormatKey, IDWriteTextFormat>>,
}

impl TextEngine {
    pub fn new(fonts: &Path) -> Result<Self> {
        // SAFETY: creates the process's shared factory.
        let factory: IDWriteFactory5 = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };
        Ok(Self {
            inter: load(&factory, &fonts.join("InterVariable.ttf"))?,
            tight: load(&factory, &fonts.join("InterTight-Black.ttf"))?,
            badge: Some(fonts.join("PlusJakartaSans.ttf"))
                .filter(|path| path.exists())
                .and_then(|path| load(&factory, &path).ok()),
            system: {
                let mut system: Option<IDWriteFontCollection1> = None;
                // SAFETY: writes the system collection into `system`.
                unsafe { factory.GetSystemFontCollection(false, &mut system, false)? };
                system.ok_or_else(windows_core::Error::empty)?.cast()?
            },
            factory,
            formats: RefCell::default(),
        })
    }

    /// Inter's family as DirectWrite has it and how many variable axes it exposes.
    pub fn inter(&self) -> (String, u32) {
        (self.inter.name.to_string(), self.inter.axes)
    }

    /// The laid out text and its size in whole pixels.
    pub fn layout(&self, text: &Text) -> Result<(IDWriteTextLayout, i32, i32)> {
        let units: Vec<u16> = text.text.encode_utf16().collect();
        let format = self.format(text)?;
        let max_height = text.line * text.max_lines as f32;
        let mut metrics = DWRITE_TEXT_METRICS::default();
        // SAFETY: the slices and the metrics live through the calls.
        let layout = unsafe {
            let layout =
                self.factory
                    .CreateTextLayout(&units, &format, text.max_width, max_height)?;
            apply_spacing(&layout, units.len(), text.spacing)?;
            // Measured untrimmed (trimmed metrics report the cut width, so a cut line looked as if it fit): text
            // that fits gets no ellipsis, not even one a rounding of its last line's box would add to text ending in
            // its own "..."; text that is cut, by its lines or sideways, keeps the format's ellipsis.
            let mut trimming = DWRITE_TRIMMING::default();
            let mut sign = None;
            format.GetTrimming(&mut trimming, &mut sign)?;
            layout.SetTrimming(&DWRITE_TRIMMING::default(), None)?;
            layout.GetMetrics(&mut metrics)?;
            if crate::line::is_cut(
                metrics.widthIncludingTrailingWhitespace,
                metrics.lineCount,
                text.max_width,
                text.max_lines,
            ) {
                layout.SetTrimming(&trimming, sign.as_ref())?;
                layout.GetMetrics(&mut metrics)?;
            } else {
                layout.SetMaxHeight(max_height + text.line)?;
            }
            layout
        };
        let lines = metrics.lineCount.clamp(1, text.max_lines);
        let width = (metrics.left + metrics.width).clamp(1.0, text.max_width);
        Ok((
            layout,
            width.ceil() as i32,
            (lines as f32 * text.line).ceil() as i32,
        ))
    }

    /// The typeset advance of `text` on one line, trailing spaces included (a lone space measures its own advance):
    /// where the next part of a line starts (ui-tokens.md §2.3 rule 8).
    pub fn advance(&self, text: &Text) -> Result<f32> {
        let units: Vec<u16> = text.text.encode_utf16().collect();
        let format = self.format(&Text {
            max_lines: 1,
            ..*text
        })?;
        let mut metrics = DWRITE_TEXT_METRICS::default();
        // SAFETY: the slice and the metrics live through the calls.
        unsafe {
            let layout = self
                .factory
                .CreateTextLayout(&units, &format, WIDEST, text.line)?;
            apply_spacing(&layout, units.len(), text.spacing)?;
            layout.GetMetrics(&mut metrics)?;
        }
        Ok(metrics.widthIncludingTrailingWhitespace)
    }

    /// A field's one line, laid out whole: its layout, width in pixels, and whether it is read from the right.
    pub fn field(&self, text: &Text) -> Result<(IDWriteTextLayout, f32, bool)> {
        let units: Vec<u16> = text.text.encode_utf16().collect();
        let format = self.format(text)?;
        let right_to_left = right_to_left(text.text);
        let mut metrics = DWRITE_TEXT_METRICS::default();
        // SAFETY: the slice and the metrics live through the calls.
        unsafe {
            let layout = self
                .factory
                .CreateTextLayout(&units, &format, WIDEST, text.line)?;
            layout.SetTrimming(&DWRITE_TRIMMING::default(), None)?;
            layout.GetMetrics(&mut metrics)?;
            let width = metrics.widthIncludingTrailingWhitespace.ceil();
            if right_to_left {
                // From its own right edge, spaces at its end included.
                layout.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING)?;
                layout.SetMaxWidth(width)?;
            }
            Ok((layout, width, right_to_left))
        }
    }

    fn format(&self, text: &Text) -> Result<IDWriteTextFormat> {
        let key = FormatKey {
            // Text borrows the family, but the cached format can outlive the page content.
            font: match text.font {
                Font::Regular => Font::Regular,
                Font::Italic => Font::Italic,
                Font::Medium => Font::Medium,
                Font::Semibold => Font::Semibold,
                Font::Bold => Font::Bold,
                Font::Black => Font::Black,
                Font::Title => Font::Title,
                Font::Badge(weight) => Font::Badge(weight),
                Font::System(name, weight) => Font::System(name.to_owned(), weight),
            },
            size: text.size.to_bits(),
            line: text.line.to_bits(),
            wraps: text.max_lines > 1,
            right_to_left: right_to_left(text.text),
            opsz: match text.font {
                Font::Regular
                | Font::Italic
                | Font::Medium
                | Font::Semibold
                | Font::Bold
                | Font::Black => {
                    (crate::layout::optical_size(text.size / crate::layout::last_scale()) * 100.0)
                        .round() as u32
                }
                _ => 0,
            },
        };
        if let Some(format) = self.formats.borrow().get(&key) {
            return Ok(format.clone());
        }
        let (family, weight) = match text.font {
            Font::Regular | Font::Italic => (&self.inter, 400),
            Font::Medium => (&self.inter, 500),
            Font::Semibold => (&self.inter, 600),
            Font::Bold => (&self.inter, 700),
            Font::Black => (&self.inter, 900),
            Font::Title => (&self.tight, 900),
            Font::Badge(weight) => (self.badge.as_ref().unwrap_or(&self.inter), weight),
            Font::System(_, weight) => (&self.inter, weight),
        };
        let (name, collection) = match text.font {
            Font::System(name, _) => (HSTRING::from(name), &self.system),
            _ => (family.name.clone(), &family.collection),
        };
        // Inter's ascent and descent (ui-tokens.yaml tokens.inter): the line box is centred on them.
        const ASCENT: f32 = 1984.0 / 2048.0;
        const DESCENT: f32 = 494.0 / 2048.0;
        // Plus Jakarta Sans' cap height (Bale.Core `CardOverlayMetrics`): a badge's capitals are centred in its line.
        const JAKARTA_CAP: f32 = 745.0 / 1000.0;
        let baseline = match text.font {
            Font::Badge(_) if self.badge.is_some() => (text.line + JAKARTA_CAP * text.size) / 2.0,
            _ => (text.line + (ASCENT - DESCENT) * text.size) / 2.0,
        };
        // SAFETY: every argument lives through the calls.
        let format = unsafe {
            let format = self.factory.CreateTextFormat(
                &name,
                collection,
                DWRITE_FONT_WEIGHT(i32::from(weight)),
                if text.font == Font::Italic {
                    DWRITE_FONT_STYLE_ITALIC
                } else {
                    DWRITE_FONT_STYLE_NORMAL
                },
                DWRITE_FONT_STRETCH_NORMAL,
                text.size,
                h!("en-US"),
            )?;
            format.SetLineSpacing(
                DWRITE_LINE_SPACING_METHOD_UNIFORM,
                text.line,
                baseline.round(),
            )?;
            format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR)?;
            if key.opsz != 0 {
                // InterVariable's opsz axis (14-32, default 14): set from the size in epx, as XAML does, so Rust text
                // is as wide as XAML's. The weight still picks wght. A system without axis support keeps the default.
                let weight_axis = DWRITE_FONT_AXIS_VALUE {
                    axisTag: DWRITE_FONT_AXIS_TAG(u32::from_le_bytes(*b"wght")),
                    value: f32::from(weight),
                };
                let optical = DWRITE_FONT_AXIS_VALUE {
                    axisTag: DWRITE_FONT_AXIS_TAG(u32::from_le_bytes(*b"opsz")),
                    value: key.opsz as f32 / 100.0,
                };
                if let Ok(format3) = format.cast::<IDWriteTextFormat3>()
                    && let Err(error) = format3.SetFontAxisValues(&[weight_axis, optical])
                {
                    log::write(&format!("text: optical size not set: {error}"));
                }
            }
            format.SetWordWrapping(if key.wraps {
                DWRITE_WORD_WRAPPING_WRAP
            } else {
                DWRITE_WORD_WRAPPING_NO_WRAP
            })?;
            if key.right_to_left {
                // Read from the right, but kept on the left edge its card or line starts on.
                format.SetReadingDirection(DWRITE_READING_DIRECTION_RIGHT_TO_LEFT)?;
                format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING)?;
            }
            let trimming = DWRITE_TRIMMING {
                granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                ..Default::default()
            };
            let ellipsis = self.factory.CreateEllipsisTrimmingSign(&format)?;
            format.SetTrimming(&trimming, &ellipsis)?;
            format
        };
        self.formats.borrow_mut().insert(key, format.clone());
        Ok(format)
    }
}

fn apply_spacing(layout: &IDWriteTextLayout, length: usize, spacing: f32) -> Result<()> {
    if spacing != 0.0 {
        let range = DWRITE_TEXT_RANGE {
            startPosition: 0,
            length: length as u32,
        };
        // SAFETY: the range is the complete UTF-16 text of this layout.
        unsafe {
            layout
                .cast::<IDWriteTextLayout1>()?
                .SetCharacterSpacing(0.0, spacing, 0.0, range)?
        };
    }
    Ok(())
}

fn load(factory: &IDWriteFactory5, path: &Path) -> Result<Family> {
    // SAFETY: the path string lives through the call; the rest are calls on live interfaces.
    unsafe {
        // DirectWrite 1903+: the font set builder 2 adds a variable font with its axis ranges and the typographic family
        // model keeps one family ("Inter Variable") whose axes a format's values set. The older builder adds only the
        // named instances, grouped in families such as "Inter Variable Text", and axis values on a format do nothing
        // there (the console's opsz stayed at 14).
        let collection: IDWriteFontCollection = match factory.cast::<IDWriteFactory6>() {
            Ok(factory6) => {
                let builder = factory6.CreateFontSetBuilder()?;
                builder.AddFontFile(&HSTRING::from(path.as_os_str()))?;
                factory6
                    .CreateFontCollectionFromFontSet(
                        &builder.CreateFontSet()?,
                        DWRITE_FONT_FAMILY_MODEL_TYPOGRAPHIC,
                    )?
                    .cast()?
            }
            Err(_) => {
                let file =
                    factory.CreateFontFileReference(&HSTRING::from(path.as_os_str()), None)?;
                let builder = factory.CreateFontSetBuilder()?;
                builder.AddFontFile(&file)?;
                factory
                    .CreateFontCollectionFromFontSet(&builder.CreateFontSet()?)?
                    .cast()?
            }
        };
        // The file's name table says what the family is called; a variable font's optical sizes may add a second
        // family, whose name is longer.
        let mut names = Vec::new();
        for index in 0..collection.GetFontFamilyCount() {
            let strings = collection.GetFontFamily(index)?.GetFamilyNames()?;
            let mut name = vec![0u16; strings.GetStringLength(0)? as usize + 1];
            strings.GetString(0, &mut name)?;
            name.pop();
            names.push(HSTRING::from_wide(&name));
        }
        log::write(&format!("font {:?}: {names:?}", path.file_name()));
        let (index, name) = names
            .into_iter()
            .enumerate()
            .min_by_key(|(_, name)| name.len())
            .ok_or_else(windows_core::Error::empty)?;
        let axes = collection
            .GetFontFamily(index as u32)
            .and_then(|family| {
                family.GetFirstMatchingFont(
                    DWRITE_FONT_WEIGHT(400),
                    DWRITE_FONT_STRETCH_NORMAL,
                    DWRITE_FONT_STYLE_NORMAL,
                )
            })
            .and_then(|font| font.CreateFontFace())
            .and_then(|face| face.cast::<IDWriteFontFace5>())
            .map(|face| face.GetFontAxisValueCount())
            .unwrap_or(0);
        log::write(&format!(
            "font {:?}: family {name}, {axes} axes",
            path.file_name()
        ));
        Ok(Family {
            collection,
            name,
            axes,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Graphics::DirectWrite::DWRITE_TRIMMING_GRANULARITY_NONE;

    #[test]
    fn tracked_eyebrow_advance_leaves_room_for_the_whole_line() -> Result<()> {
        let fonts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/Bale.Xbox/Assets/Fonts");
        let engine = TextEngine::new(&fonts)?;
        let size = 9.46 * 2.0;
        let mut eyebrow = Text {
            text: "TRACKS",
            font: Font::Semibold,
            size,
            line: (size * 1.21_f32).round(),
            color: u32::MAX,
            max_width: WIDEST,
            max_lines: 1,
            spacing: 0.0,
        };
        let untracked = engine.advance(&eyebrow)?;
        eyebrow.spacing = 0.14 * size;
        let tracked = engine.advance(&eyebrow)?;
        assert!(tracked > untracked + 4.0 * eyebrow.spacing);

        eyebrow.max_width = tracked.ceil();
        let (layout, width, _) = engine.layout(&eyebrow)?;
        let mut trimming = DWRITE_TRIMMING::default();
        let mut sign = None;
        // SAFETY: the layout is live and both outputs are writable.
        unsafe { layout.GetTrimming(&mut trimming, &mut sign)? };
        assert_eq!(width, tracked.ceil() as i32);
        assert!(trimming.granularity == DWRITE_TRIMMING_GRANULARITY_NONE);
        Ok(())
    }
}
