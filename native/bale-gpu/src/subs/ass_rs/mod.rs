//! ass-rs, a renderer for ASS scripts in Rust (<https://github.com/Zorro92/ass-rs>), to compare with libass on the console: only in
//! a debug build (`debug-probes`), and only for whole scripts, never for live captions. The debug server says which of the two loads
//! the next script (`suboverlay renderer`); `renderers` holds both.
//!
//! This is ass-rs in the overlay's terms: `script` parses, `fonts` and `directwrite` find the fonts, `counts` counts for the debug
//! server. Nothing here draws. A panic or an error in ass-rs ends as a [`Why`], and `renderers` gives the script to libass.

pub mod counts;
#[cfg(windows)]
pub mod directwrite;
pub mod fonts;
pub mod script;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ass_renderer::backends::coverage::RenderBitmap;
use ass_renderer::backends::software::SoftwareBackend;
use ass_renderer::cache::{CacheLimits, CacheUsage};
use ass_renderer::{RenderContext, Renderer, Script};
use fontdb::Database;

use self::counts::{Why, counts};
use self::fonts::{Picker, SystemFonts};
use self::script::ParsedScript;
use super::Layout;
use super::mask::Mask;
use super::schedule::Schedule;

/// What ass-rs may keep between frames, in bytes. By itself it would keep ten times as much, of the memory that the film needs.
/// Fonts that are given to it (`Session::given`) come on top.
const CACHE_LIMITS: CacheLimits = CacheLimits {
    masks: 64 << 20,
    fonts: 48 << 20,
};

/// Where and how large the video is in the frame. ass-rs knows no margins: it draws a picture as large as the video.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Place {
    /// The video's left and top edge.
    corner: (i32, i32),
    /// What of the video is in the frame; it can be nothing.
    size: (u32, u32),
    storage: (u32, u32),
}

impl Place {
    fn of(layout: &Layout) -> Self {
        let [top, bottom, left, right] = layout.margins();
        let rest = |whole: u32, before: i32, after: i32| {
            u32::try_from(i64::from(whole) - i64::from(before) - i64::from(after)).unwrap_or(0)
        };
        let (width, height) = layout.storage_size();
        Place {
            corner: (left, top),
            size: (
                rest(layout.width, left, right),
                rest(layout.height, top, bottom),
            ),
            storage: (width.unsigned_abs(), height.unsigned_abs()),
        }
    }

    fn is_empty(&self) -> bool {
        self.size.0 == 0 || self.size.1 == 0
    }
}

/// ass-rs with the fonts of one overlay.
pub struct Session {
    system: Arc<dyn SystemFonts>,
    place: Place,
    /// The film's and the server's fonts that aren't in `fonts` yet.
    given: Vec<Vec<u8>>,
    /// The fonts that were given and, after them, the installed ones.
    fonts: Option<Database>,
    drawing: Option<Drawing>,
}

/// ass-rs's renderer with all its caches. Its frames are as large as `Session::place`.
struct Drawing {
    renderer: Renderer,
    default_family: &'static str,
}

/// A loaded script, and what it shows.
pub struct Track {
    script: ParsedScript,
    default_family: &'static str,
    /// The masks of the last picture, none of them empty. `None`: nothing was drawn yet.
    shown: Option<Vec<RenderBitmap>>,
    corner: (i32, i32),
}

impl Session {
    pub fn new(system: Arc<dyn SystemFonts>, layout: &Layout) -> Self {
        counts().no_fonts_given();
        Session {
            system,
            place: Place::of(layout),
            given: Vec::new(),
            fonts: None,
            drawing: None,
        }
    }

    /// The next picture has to be asked for with `always`.
    pub fn set_layout(&mut self, layout: &Layout) {
        let place = Place::of(layout);
        if place.size != self.place.size {
            // A context can't change its size. libass drops what it keeps too.
            self.drawing = None;
        } else if let Some(drawing) = &mut self.drawing {
            let (width, height) = place.storage;
            let context = drawing.renderer.context_mut();
            context.set_storage_resolution(width, height);
        }
        self.place = place;
    }

    /// Adds a font of the film's or the server's, for this and every later script.
    pub fn add_font(&mut self, bytes: Vec<u8>) {
        if !bytes.is_empty() {
            counts().fonts_given(bytes.len());
            self.given.push(bytes);
        }
    }

    /// `None` for what isn't a script. The fonts are looked for later, by [`Session::prepare`].
    pub fn load(&self, script: &[u8], default_family: &'static str) -> Result<Option<Track>, Why> {
        let parsed = guarded(|| ParsedScript::parse(script)).ok_or(Why::ParsePanic)?;
        Ok(parsed.map(|script| Track {
            script,
            default_family,
            shown: None,
            corner: self.place.corner,
        }))
    }

    /// Frees what is only needed to draw, since libass draws now. The fonts stay.
    pub fn rest(&mut self) {
        self.drawing = None;
        counts().kept(CacheUsage::default());
    }

    /// Looks for the fonts and starts the renderer for `track`, unless it runs.
    pub fn prepare(&mut self, track: &Track) -> Result<(), Why> {
        if self.place.is_empty() {
            return Ok(());
        }
        self.add_given_fonts()?;
        match &mut self.drawing {
            Some(drawing) if drawing.default_family == track.default_family => {}
            Some(drawing) => {
                let picker = Self::picker(&self.system, track);
                drawing.renderer.context_mut().set_platform_fonts(picker);
                drawing.default_family = track.default_family;
            }
            None => {
                let renderer = guarded(|| self.start(track)).ok_or(Why::StartPanic)??;
                self.drawing = Some(Drawing {
                    renderer,
                    default_family: track.default_family,
                });
            }
        }
        Ok(())
    }

    /// Puts the fonts that were given since the last time before the others: of two with one name, the film's own is used.
    fn add_given_fonts(&mut self) -> Result<(), Why> {
        if self.fonts.is_some() && self.given.is_empty() {
            return Ok(());
        }
        let known = self.fonts.take();
        let given = std::mem::take(&mut self.given);
        let fonts = guarded(|| {
            let known = known.unwrap_or_else(|| {
                let installed = self.system.installed();
                counts().fonts_found(installed.found);
                installed.database.clone()
            });
            let mut context = RenderContext::with_font_database(1, 1, known);
            context.add_fonts(given);
            context.font_database().clone()
        });
        self.fonts = Some(fonts.ok_or(Why::StartPanic)?);
        self.drawing = None;
        Ok(())
    }

    fn start(&self, track: &Track) -> Result<Renderer, Why> {
        let ((width, height), storage) = (self.place.size, self.place.storage);
        let fonts = self.fonts.clone().unwrap_or_default();
        let mut context = RenderContext::with_font_database(width, height, fonts);
        context.set_platform_fonts(Self::picker(&self.system, track));
        context.set_storage_resolution(storage.0, storage.1);
        let backend = SoftwareBackend::new(&context).map_err(|_| Why::StartError)?;
        let renderer = Renderer::with_backend(context, Box::new(backend));
        let mut renderer = renderer.map_err(|_| Why::StartError)?;
        renderer.set_cache_limits(CACHE_LIMITS);
        Ok(renderer)
    }

    fn picker(system: &Arc<dyn SystemFonts>, track: &Track) -> Picker {
        Picker {
            system: Arc::clone(system),
            default_family: track.default_family,
        }
    }

    /// Draws `track` at `now_ms` for [`Track::masks`]. False when nothing changed since the last time.
    pub fn render(&mut self, track: &mut Track, now_ms: i64) -> Result<bool, Why> {
        let prepared = self.prepare(track);
        let start = Instant::now();
        let drawn = prepared.and_then(|()| self.draw(track.script.script(), now_ms));
        let took = start.elapsed();
        let mut drawn = drawn.inspect_err(|_| track.shown = None)?;
        let all = drawn.len();
        // Masks with colours of their own: the renderer has none yet, and the overlay's atlas no place for them.
        drawn.retain(|bitmap| matches!(bitmap, RenderBitmap::Coverage { .. }));
        let left_out = all - drawn.len();
        drawn.retain(|bitmap| mask(bitmap, (0, 0)).is_some());
        let is_changed = track.show(drawn, self.place.corner);
        let drawing = self.drawing.as_ref();
        let usage = drawing.map(|drawing| drawing.renderer.cache_usage());
        let mut counts = counts();
        counts.kept(usage.unwrap_or_default());
        counts.rendered(took, is_changed);
        if is_changed {
            counts.left_out(left_out);
        }
        Ok(is_changed)
    }

    fn draw(&mut self, script: &Script<'_>, now_ms: i64) -> Result<Vec<RenderBitmap>, Why> {
        // No video to draw over, or a time before the film, which ass-rs can't be told.
        let (Some(drawing), Ok(now_ms)) = (&mut self.drawing, u64::try_from(now_ms)) else {
            return Ok(Vec::new());
        };
        let now = Duration::from_millis(now_ms);
        let drawn = guarded(|| drawing.renderer.render_frame_bitmaps(script, now));
        let drawn = drawn.ok_or(Why::RenderPanic);
        // After a panic the renderer can be in any state.
        drawn
            .and_then(|drawn| drawn.map_err(|_| Why::RenderError))
            .inspect_err(|_| self.drawing = None)
    }
}

/// What `work` gives, `None` if it panics. What it works on has to be dropped then.
fn guarded<T>(work: impl FnOnce() -> T) -> Option<T> {
    catch_unwind(AssertUnwindSafe(work)).ok()
}

impl Track {
    /// Number of events (dialogue lines).
    pub fn events(&self) -> u32 {
        self.script.events()
    }

    /// When the picture changes.
    pub fn schedule(&self) -> Schedule {
        self.script.schedule()
    }

    /// The script, for libass to take it over.
    pub fn text(&self) -> &str {
        self.script.text()
    }

    fn show(&mut self, drawn: Vec<RenderBitmap>, corner: (i32, i32)) -> bool {
        let is_same = |shown: &Vec<RenderBitmap>| {
            let mut pairs = shown.iter().zip(&drawn);
            shown.len() == drawn.len() && pairs.all(|(one, other)| is_same(one, other))
        };
        let is_changed = self.corner != corner || !self.shown.as_ref().is_some_and(is_same);
        self.corner = corner;
        self.shown = Some(drawn);
        is_changed
    }

    /// The masks of the last picture, in drawing order.
    pub fn masks(&self) -> Masks<'_> {
        Masks {
            rest: self.shown.as_deref().unwrap_or_default().iter(),
            corner: self.corner,
        }
    }
}

/// Whether two masks look alike because they are one: ass-rs keeps the masks that it has drawn, and libass goes by the same.
fn is_same(one: &RenderBitmap, other: &RenderBitmap) -> bool {
    let (
        RenderBitmap::Coverage { coverage, .. },
        RenderBitmap::Coverage {
            coverage: others, ..
        },
    ) = (one, other)
    else {
        return false;
    };
    let look = |bitmap| {
        mask(bitmap, (0, 0)).map(|mask| (mask.x, mask.y, mask.width, mask.height, mask.color))
    };
    Arc::ptr_eq(coverage, others) && look(one) == look(other)
}

/// The overlay's mask for `bitmap`, in a frame where the video's corner is. `None`: there is nothing to draw, or it has colours.
fn mask(bitmap: &RenderBitmap, corner: (i32, i32)) -> Option<Mask<'_>> {
    let RenderBitmap::Coverage {
        width,
        height,
        coverage,
        x,
        y,
        color: [red, green, blue, opacity],
    } = bitmap
    else {
        return None;
    };
    let size = *width as usize * *height as usize;
    let coverage = coverage.get(..size).filter(|_| size > 0)?;
    Some(Mask {
        x: x.saturating_add(corner.0),
        y: y.saturating_add(corner.1),
        width: *width,
        height: *height,
        stride: *width as usize,
        coverage,
        color: u32::from_be_bytes([*red, *green, *blue, 255 - opacity]),
    })
}

#[derive(Clone)]
pub struct Masks<'a> {
    rest: std::slice::Iter<'a, RenderBitmap>,
    corner: (i32, i32),
}

impl<'a> Iterator for Masks<'a> {
    type Item = Mask<'a>;

    fn next(&mut self) -> Option<Mask<'a>> {
        self.rest.find_map(|bitmap| mask(bitmap, self.corner))
    }
}

#[cfg(test)]
mod tests;
