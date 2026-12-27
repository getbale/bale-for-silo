//! The layer that draws: bale_gpu.dll on the console, and in the tests one that writes down what it is told. A result below
//! 0 is a failure's HRESULT, which the layer itself has logged.

use std::sync::{Arc, PoisonError, RwLock};

use super::layout::Layout;

/// The layer was destroyed before the call.
pub const CLOSED: i32 = 0x8000_0013_u32 as i32;

/// Decodes a window of a .sup file up to a time of the film in milliseconds, for a video of this size (0: unknown). From
/// any thread.
pub type DecodeWindow<W> = Arc<dyn Fn(&[u8], i64, (u32, u32)) -> Option<W> + Send + Sync>;

/// Makes what draws. Only on the UI thread.
pub trait DrawingLayer {
    type Overlay: Overlay;
    type Captions: Captions<Self::Overlay>;
    type Window: Window;

    /// None: the film goes on without subtitles.
    fn overlay(&self, layout: &Layout) -> Option<Self::Overlay>;
    /// None: the film goes on without closed captions.
    fn captions(&self) -> Option<Self::Captions>;
    fn window_decoder(&self) -> DecodeWindow<Self::Window>;
}

/// Subtitles over the film, drawn by a thread of their own. Every call can come from any thread. Dropping it takes them off
/// the screen: on the UI thread, once no call runs.
pub trait Overlay: Send + Sync + 'static {
    fn set_layout(&self, layout: &Layout) -> i32;
    fn set_cover(&self, cover: Cover, milliseconds: u32) -> i32;
    /// Takes as long as the text takes to read. `format`: as subtitles.rs numbers them.
    fn load_text(&self, format: u32, text: &[u8], style: &Style) -> i32;
    /// For the texts that are loaded after it.
    fn add_font(&self, name: &str, data: &[u8]) -> i32;
    /// Pictures stay bound.
    fn clear(&self) -> i32;
    /// Draws what comes under this token; 0 for nothing.
    fn bind_pictures(&self, token: u64) -> i32;
    fn set_clock(&self, position_ms: i64, rate: f64, is_playing: bool) -> i32;
    fn stats(&self) -> Option<OverlayStats>;
}

/// Finds the closed captions in the packets that the FFmpeg source hands over under a token. Only on the UI thread.
/// Dropping it ends its captions on the overlay.
pub trait Captions<O> {
    fn register(&self, token: u64) -> i32;
    /// CC1 to CC4. What an earlier channel showed goes.
    fn select(&self, channel: u32) -> i32;
    fn attach(&self, overlay: &O, style: &Style) -> i32;
    fn detach(&self) -> i32;
    /// The `SEEN` bits of captions.rs.
    fn seen(&self) -> u32;
    fn stats(&self) -> Option<CaptionStats>;
}

/// The pictures of a window of a .sup file.
pub trait Window: Send + 'static {
    /// Shows them under this token, from this place of the film on.
    fn bind(&self, token: u64, position_ms: i64) -> i32;
}

/// What the player's controls cover, in effective pixels from the bottom: the lines there rise.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cover {
    pub reach: f32,
    pub rise: f32,
}

/// How SubRip, WebVTT and captions look. ASS and pictures bring their own look.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Style {
    pub look: Look,
    pub font: String,
}

/// bale_gpu.dll's `TextStyle`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C)]
pub struct Look {
    pub font_size: u32,
    pub primary_colour: u32,
    pub outline_colour: u32,
    pub back_colour: u32,
    pub border_style: u32,
    pub outline: f32,
    pub shadow: f32,
    pub alignment: u32,
    pub margin_v: u32,
}

/// bale_gpu.dll's `BaleSubStats`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C)]
pub struct OverlayStats {
    pub presents: u64,
    pub renders: u64,
    pub last_render_us: u32,
    pub max_render_us: u32,
    pub images: u32,
    pub events: u32,
    pub width: u32,
    pub height: u32,
}

/// bale_gpu.dll's `BaleCcStats`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C)]
pub struct CaptionStats {
    pub packets: u64,
    pub caption_packets: u64,
    pub pairs: u64,
    pub cues: u64,
    pub late: u32,
    pub depth: u32,
    pub flushes: u32,
    pub seen: u32,
}

/// An overlay that a worker may load into while the UI thread moves its clock. Only taking it away waits, for the one call
/// that runs: whatever the worker still wants to do after that finds it closed.
pub struct Shared<O> {
    /// Tells it from an earlier overlay.
    pub number: u64,
    overlay: Arc<RwLock<Option<O>>>,
}

impl<O> Clone for Shared<O> {
    fn clone(&self) -> Self {
        Shared {
            number: self.number,
            overlay: self.overlay.clone(),
        }
    }
}

impl<O> Shared<O> {
    pub fn new(number: u64, overlay: O) -> Self {
        Shared {
            number,
            overlay: Arc::new(RwLock::new(Some(overlay))),
        }
    }

    pub fn call(&self, call: impl FnOnce(&O) -> i32) -> i32 {
        self.ask(call).unwrap_or(CLOSED)
    }

    pub fn ask<T>(&self, call: impl FnOnce(&O) -> T) -> Option<T> {
        let overlay = self.overlay.read().unwrap_or_else(PoisonError::into_inner);
        overlay.as_ref().map(call)
    }

    pub fn destroy(self) {
        let mut overlay = self.overlay.write().unwrap_or_else(PoisonError::into_inner);
        drop(overlay.take());
    }
}
