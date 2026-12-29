//! What draws the player's subtitles on the console: bale_gpu.dll, behind the traits of bale-core's player_subtitles. Its
//! functions come in tables, so that a console without them only plays without subtitles, and the tests can bring their own.
//! A failure is logged with fixed words and a number, never with a text, a font's name or an address.

use std::ffi::c_void;
use std::marker::PhantomData;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use bale_core::player_subtitles::layer::{
    CaptionStats, Captions, Cover, DecodeWindow, DrawingLayer, Look, Overlay, OverlayStats, Style,
    Window,
};
use bale_core::player_subtitles::layout::Layout;

type Pointer = *mut c_void;

/// bale_gpu.dll's versions of what is called here (its `SUB_ABI_VERSION` and `CC_ABI_VERSION`).
pub const SUBTITLES_ABI: u32 = 5;
pub const CAPTIONS_ABI: u32 = 1;

/// An empty text, which bale_gpu.dll isn't asked about (E_INVALIDARG).
const NOTHING_TO_READ: i32 = 0x8007_0057_u32 as i32;

macro_rules! functions {
    ($(#[$note:meta])* $name:ident { $($function:ident: fn($($argument:ty),*) $(-> $answer:ty)?;)* }) => {
        $(#[$note])*
        #[derive(Clone, Copy)]
        pub struct $name {
            $(pub $function: unsafe extern "C" fn($($argument),*) $(-> $answer)?,)*
        }

        impl $name {
            /// Every function with what it takes and answers, for the comparison with bale_gpu.dll's own.
            #[cfg(test)]
            #[allow(dead_code, reason = "FFmpeg's sources aren't here to compare with")]
            pub(crate) const SIGNATURES: &[(&str, &[&str], &str)] =
                &[$((stringify!($function), &[$(stringify!($argument)),*], stringify!($($answer)?)),)*];

            /// None when `export` doesn't know one of them.
            ///
            /// # Safety
            /// What `export` gives for a name is bale_gpu.dll's function of that name.
            pub unsafe fn find(
                export: impl Fn(&std::ffi::CStr) -> Option<$crate::gpu_layer::Export>,
            ) -> Option<Self> {
                Some(Self {
                    $($function: {
                        let name = concat!(stringify!($function), "\0");
                        let found = export(std::ffi::CStr::from_bytes_with_nul(name.as_bytes()).ok()?)?;
                        // SAFETY: the caller's promise; the signatures are those of native/bale-gpu/src/lib.rs, which a
                        // test compares.
                        unsafe {
                            std::mem::transmute::<$crate::gpu_layer::Export, unsafe extern "C" fn($($argument),*) $(-> $answer)?>(found)
                        }
                    },)*
                })
            }
        }
    };
}
pub(crate) use functions;

/// A function of a library before it is known what it takes.
pub type Export = unsafe extern "system" fn() -> isize;

functions! {
    /// The overlay, and the pictures of a .sup file.
    SubtitleFunctions {
        bale_sub_overlay_create: fn(Pointer, u32, u32, *mut Pointer) -> i32;
        bale_sub_overlay_set_layout: fn(Pointer, u32, u32, f32, f32, f32, f32, f32, f32) -> i32;
        bale_sub_overlay_set_cover: fn(Pointer, f32, f32, u32) -> i32;
        bale_sub_overlay_load_text_styled: fn(Pointer, u32, *const u8, usize, *const Look, *const u8, usize) -> i32;
        bale_sub_overlay_add_font: fn(Pointer, *const u8, usize, *const u8, usize) -> i32;
        bale_sub_overlay_clear: fn(Pointer) -> i32;
        bale_sub_overlay_bind_bitmaps: fn(Pointer, u64) -> i32;
        bale_sub_overlay_set_clock: fn(Pointer, i64, f64, u32) -> i32;
        bale_sub_overlay_stats: fn(Pointer, *mut OverlayStats) -> i32;
        bale_sub_overlay_destroy: fn(Pointer);
        bale_sub_pgs_decode: fn(*const u8, usize, i64, u32, u32, *mut Pointer) -> i32;
        bale_sub_pgs_bind: fn(u64, Pointer, i64) -> i32;
        bale_sub_pgs_destroy: fn(Pointer);
    }
}

functions! {
    /// The decoder of the closed captions in the video.
    CaptionFunctions {
        bale_cc_create: fn(*mut Pointer) -> i32;
        bale_cc_register: fn(Pointer, u64) -> i32;
        bale_cc_select: fn(Pointer, u32, u32) -> i32;
        bale_cc_seen: fn(Pointer) -> u32;
        bale_cc_stats: fn(Pointer, *mut CaptionStats) -> i32;
        bale_cc_attach: fn(Pointer, Pointer, *const Look, *const u8, usize, u32) -> i32;
        bale_cc_detach: fn(Pointer) -> i32;
        bale_cc_destroy: fn(Pointer);
    }
}

/// Why there are no functions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Missing {
    Library,
    Function,
    /// The library has another version of them.
    Abi(u32),
}

impl Missing {
    /// As the log has always named it.
    fn line(self, part: &str, expected: u32) -> String {
        match self {
            Missing::Library => {
                format!("{part}: create FAILS (DllNotFoundException 0x80131524)")
            }
            Missing::Function => {
                format!("{part}: create FAILS (EntryPointNotFoundException 0x80131523)")
            }
            Missing::Abi(found) => format!("{part}: ABI {found} (expected {expected}); disabled"),
        }
    }
}

pub type Log = Arc<dyn Fn(&str) + Send + Sync>;

/// Where the functions come from. Asked whenever something is made with them.
#[derive(Clone, Copy)]
pub struct Libraries {
    pub subtitles: fn() -> Result<SubtitleFunctions, Missing>,
    pub captions: fn() -> Result<CaptionFunctions, Missing>,
}

/// Where an overlay shows its swap chain, by the object that takes it.
#[derive(Clone, Copy)]
pub enum Target {
    /// A SwapChainPanel of a host's. It scales the swap chain as the window is, which the overlay
    /// takes back.
    Panel(Pointer),
    /// Something that takes it as a panel does, and shows it pixel for pixel.
    Pixels(Pointer),
}

pub struct GpuLayer {
    target: Target,
    libraries: Libraries,
    log: Log,
}

impl GpuLayer {
    /// # Safety
    /// The target's pointer is null or a live object, which outlives the layer.
    pub unsafe fn new(target: Target, libraries: Libraries, log: Log) -> Self {
        GpuLayer {
            target,
            libraries,
            log,
        }
    }
}

const OVERLAY: &str = "Subtitle overlay";
const CAPTIONS: &str = "Closed captions";

/// Logs a failed call. Answers the result either way.
fn checked(log: &Log, part: &str, call: &str, result: i32) -> i32 {
    if result < 0 {
        log(&format!("{part}: {call} FAILS 0x{result:08X}"));
    }
    result
}

impl DrawingLayer for GpuLayer {
    type Overlay = GpuOverlay;
    type Captions = GpuCaptions;
    type Window = GpuWindow;

    fn overlay(&self, layout: &Layout) -> Option<GpuOverlay> {
        let functions = (self.libraries.subtitles)()
            .map_err(|missing| (self.log)(&missing.line(OVERLAY, SUBTITLES_ABI)))
            .ok()?;
        let (taker, pixels) = match self.target {
            Target::Panel(panel) => (panel, None),
            Target::Pixels(taker) => (taker, Some(Mutex::default())),
        };
        if taker.is_null() {
            (self.log)("Subtitle overlay: panel pointer unavailable; disabled");
            return None;
        }
        let mut overlay = std::ptr::null_mut();
        // SAFETY: the target is live (see `new`) and the output writable.
        let result = unsafe {
            (functions.bale_sub_overlay_create)(taker, layout.width, layout.height, &mut overlay)
        };
        if result < 0 || overlay.is_null() {
            (self.log)(&format!("{OVERLAY}: create FAILS 0x{result:08X}"));
            return None;
        }
        (self.log)(&format!(
            "{OVERLAY}: created {}x{}",
            layout.width, layout.height
        ));
        let overlay = GpuOverlay {
            overlay,
            functions,
            log: self.log.clone(),
            pixels,
        };
        overlay.set_layout(layout);
        Some(overlay)
    }

    fn captions(&self) -> Option<GpuCaptions> {
        let functions = (self.libraries.captions)()
            .map_err(|missing| (self.log)(&missing.line(CAPTIONS, CAPTIONS_ABI)))
            .ok()?;
        let mut captions = std::ptr::null_mut();
        // SAFETY: the output is writable.
        let result = unsafe { (functions.bale_cc_create)(&mut captions) };
        if result < 0 || captions.is_null() {
            (self.log)(&format!("{CAPTIONS}: create FAILS 0x{result:08X}"));
            return None;
        }
        Some(GpuCaptions {
            captions,
            functions,
            log: self.log.clone(),
            ui_thread_only: PhantomData,
        })
    }

    fn window_decoder(&self) -> DecodeWindow<GpuWindow> {
        let functions = (self.libraries.subtitles)().ok();
        Arc::new(move |data, end_ms, (width, height)| {
            let functions = functions?;
            let mut window = std::ptr::null_mut();
            // SAFETY: the bytes are readable during the call, and the output is writable.
            let result = unsafe {
                (functions.bale_sub_pgs_decode)(
                    data.as_ptr(),
                    data.len(),
                    end_ms,
                    width,
                    height,
                    &mut window,
                )
            };
            (result >= 0 && !window.is_null()).then(|| GpuWindow { window, functions })
        })
    }
}

pub struct GpuOverlay {
    /// Live until this is dropped.
    overlay: Pointer,
    functions: SubtitleFunctions,
    log: Log,
    /// Of an overlay that is shown pixel for pixel: it knows no scale, so its sizes are made pixels here.
    pixels: Option<Mutex<Pixels>>,
}

/// What the overlay was told last.
#[derive(Default)]
struct Pixels {
    /// To an effective one.
    scale: f32,
    /// In effective pixels.
    cover: Option<Cover>,
}

// SAFETY: bale_gpu.dll takes an overlay's calls from any thread, also several at once. Only making and destroying it
// belongs on the UI thread, which `Overlay` asks of its owner.
unsafe impl Send for GpuOverlay {}
// SAFETY: as above.
unsafe impl Sync for GpuOverlay {}

impl GpuOverlay {
    fn checked(&self, call: &str, result: i32) -> i32 {
        checked(&self.log, OVERLAY, call, result)
    }

    fn pixels(&self) -> Option<MutexGuard<'_, Pixels>> {
        let pixels = self.pixels.as_ref()?;
        Some(pixels.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// The scale that it is told, and the cover to tell it again: in pixels that is another one after a change of scale.
    fn scale_for(&self, layout: &Layout) -> ((f32, f32), Option<Cover>) {
        let Some(mut pixels) = self.pixels() else {
            return (layout.scale, None);
        };
        let is_other = std::mem::replace(&mut pixels.scale, layout.scale.1) != layout.scale.1;
        ((1.0, 1.0), pixels.cover.filter(|_| is_other))
    }
}

impl Overlay for GpuOverlay {
    fn set_layout(&self, layout: &Layout) -> i32 {
        let [left, top, width, height] = layout.video;
        let (scale, cover) = self.scale_for(layout);
        // SAFETY: the overlay is live.
        let result = unsafe {
            (self.functions.bale_sub_overlay_set_layout)(
                self.overlay,
                layout.width,
                layout.height,
                scale.0,
                scale.1,
                left,
                top,
                width,
                height,
            )
        };
        if let Some(cover) = cover {
            self.set_cover(cover, 0);
        }
        self.checked("layout", result)
    }

    fn set_cover(&self, cover: Cover, milliseconds: u32) -> i32 {
        let scale = self.pixels().map_or(1.0, |mut pixels| {
            pixels.cover = Some(cover);
            pixels.scale
        });
        let (reach, rise) = (cover.reach * scale, cover.rise * scale);
        let set_cover = self.functions.bale_sub_overlay_set_cover;
        // SAFETY: the overlay is live.
        let result = unsafe { set_cover(self.overlay, reach, rise, milliseconds) };
        self.checked("cover", result)
    }

    fn load_text(&self, format: u32, text: &[u8], style: &Style) -> i32 {
        if text.is_empty() {
            return NOTHING_TO_READ;
        }
        // SAFETY: the overlay is live, and the text, the look and the font's name are readable during the call.
        let result = unsafe {
            (self.functions.bale_sub_overlay_load_text_styled)(
                self.overlay,
                format,
                text.as_ptr(),
                text.len(),
                &style.look,
                style.font.as_ptr(),
                style.font.len(),
            )
        };
        self.checked("load", result)
    }

    fn add_font(&self, name: &str, data: &[u8]) -> i32 {
        // SAFETY: the overlay is live, and the name and the font are readable during the call.
        let result = unsafe {
            (self.functions.bale_sub_overlay_add_font)(
                self.overlay,
                name.as_ptr(),
                name.len(),
                data.as_ptr(),
                data.len(),
            )
        };
        self.checked("font", result)
    }

    fn clear(&self) -> i32 {
        // SAFETY: the overlay is live.
        let result = unsafe { (self.functions.bale_sub_overlay_clear)(self.overlay) };
        self.checked("clear", result)
    }

    fn bind_pictures(&self, token: u64) -> i32 {
        // SAFETY: the overlay is live.
        let result = unsafe { (self.functions.bale_sub_overlay_bind_bitmaps)(self.overlay, token) };
        self.checked("bind bitmaps", result)
    }

    fn set_clock(&self, position_ms: i64, rate: f64, is_playing: bool) -> i32 {
        let set_clock = self.functions.bale_sub_overlay_set_clock;
        // SAFETY: the overlay is live.
        let result = unsafe { set_clock(self.overlay, position_ms, rate, is_playing.into()) };
        self.checked("clock", result)
    }

    fn stats(&self) -> Option<OverlayStats> {
        let mut stats = OverlayStats::default();
        // SAFETY: the overlay is live and the output writable.
        let result = unsafe { (self.functions.bale_sub_overlay_stats)(self.overlay, &mut stats) };
        (self.checked("stats", result) >= 0).then_some(stats)
    }
}

impl Drop for GpuOverlay {
    fn drop(&mut self) {
        // SAFETY: this was the overlay's last owner, so no call on it runs or comes.
        unsafe { (self.functions.bale_sub_overlay_destroy)(self.overlay) };
        (self.log)("Subtitle overlay: destroyed");
    }
}

pub struct GpuCaptions {
    /// Live until this is dropped.
    captions: Pointer,
    functions: CaptionFunctions,
    log: Log,
    ui_thread_only: PhantomData<*const ()>,
}

impl GpuCaptions {
    fn checked(&self, call: &str, result: i32) -> i32 {
        checked(&self.log, CAPTIONS, call, result)
    }
}

impl Captions<GpuOverlay> for GpuCaptions {
    fn register(&self, token: u64) -> i32 {
        // SAFETY: the decoder is live.
        let result = unsafe { (self.functions.bale_cc_register)(self.captions, token) };
        self.checked("register", result)
    }

    fn select(&self, channel: u32) -> i32 {
        // The 0 is for no CEA-708 service: those aren't decoded.
        // SAFETY: the decoder is live.
        let result = unsafe { (self.functions.bale_cc_select)(self.captions, channel, 0) };
        self.checked("select", result)
    }

    fn attach(&self, overlay: &GpuOverlay, style: &Style) -> i32 {
        // SAFETY: the decoder and the overlay are live, and the look and the font's name are readable during the call. The
        // 0 keeps the captions' own colours and italics.
        let result = unsafe {
            (self.functions.bale_cc_attach)(
                self.captions,
                overlay.overlay,
                &style.look,
                style.font.as_ptr(),
                style.font.len(),
                0,
            )
        };
        overlay.checked("captions", self.checked("attach", result))
    }

    fn detach(&self) -> i32 {
        // SAFETY: the decoder is live.
        let result = unsafe { (self.functions.bale_cc_detach)(self.captions) };
        self.checked("detach", result)
    }

    fn seen(&self) -> u32 {
        // SAFETY: the decoder is live.
        unsafe { (self.functions.bale_cc_seen)(self.captions) }
    }

    fn stats(&self) -> Option<CaptionStats> {
        let mut stats = CaptionStats::default();
        // SAFETY: the decoder is live and the output writable.
        let result = unsafe { (self.functions.bale_cc_stats)(self.captions, &mut stats) };
        (self.checked("stats", result) >= 0).then_some(stats)
    }
}

impl Drop for GpuCaptions {
    /// A packet that the source hands over just now is still read; the next finds no decoder.
    fn drop(&mut self) {
        // SAFETY: nobody else has the decoder.
        unsafe { (self.functions.bale_cc_destroy)(self.captions) };
    }
}

pub struct GpuWindow {
    /// Live until this is dropped.
    window: Pointer,
    functions: SubtitleFunctions,
}

// SAFETY: decoded pictures belong to no thread, and this is their only owner.
unsafe impl Send for GpuWindow {}

impl Window for GpuWindow {
    fn bind(&self, token: u64, position_ms: i64) -> i32 {
        // SAFETY: the window is live.
        unsafe { (self.functions.bale_sub_pgs_bind)(token, self.window, position_ms) }
    }
}

impl Drop for GpuWindow {
    fn drop(&mut self) {
        // SAFETY: nobody else has the window.
        unsafe { (self.functions.bale_sub_pgs_destroy)(self.window) };
    }
}

#[cfg(test)]
#[path = "gpu_layer_tests.rs"]
mod tests;
