//! Where subtitles are drawn: over the player's whole panel, in physical pixels, with the video's rectangle in it.

/// A layer has no more pixels than this to a side.
const MAX_PIXELS: f64 = 16_384.0;

/// The panel as XAML knows it. Before its first layout it has no size.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C)]
pub struct Panel {
    /// Effective pixels.
    pub width: f64,
    pub height: f64,
    /// Physical pixels to an effective one.
    pub scale_x: f64,
    pub scale_y: f64,
    /// The size of the video that plays; 0 while it is unknown.
    pub video_width: u32,
    pub video_height: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    pub width: u32,
    pub height: u32,
    pub scale: (f32, f32),
    /// Left, top, width and height.
    pub video: [f32; 4],
}

impl Layout {
    pub fn of(panel: &Panel) -> Self {
        let scale = (usable_scale(panel.scale_x), usable_scale(panel.scale_y));
        let width = pixels(panel.width * scale.0);
        let height = pixels(panel.height * scale.1);
        Layout {
            width,
            height,
            scale: (scale.0 as f32, scale.1 as f32),
            video: video_rectangle((width, height), (panel.video_width, panel.video_height)),
        }
    }
}

/// The largest rectangle of the video's shape, in the middle, as the picture itself is shown (Stretch="Uniform"). A video
/// whose size is unknown fills the panel.
fn video_rectangle((width, height): (u32, u32), video: (u32, u32)) -> [f32; 4] {
    if video.0 == 0 || video.1 == 0 {
        return [0.0, 0.0, width as f32, height as f32];
    }
    let (width, height) = (f64::from(width), f64::from(height));
    let (video_width, video_height) = (f64::from(video.0), f64::from(video.1));
    let fit = (width / video_width).min(height / video_height);
    let (fit_width, fit_height) = (video_width * fit, video_height * fit);
    [
        ((width - fit_width) / 2.0) as f32,
        ((height - fit_height) / 2.0) as f32,
        fit_width as f32,
        fit_height as f32,
    ]
}

fn usable_scale(scale: f64) -> f64 {
    if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    }
}

/// A layer needs a pixel at least, also before the panel has a size.
fn pixels(size: f64) -> u32 {
    if size.is_finite() && size >= 1.0 {
        size.round_ties_even().min(MAX_PIXELS) as u32
    } else {
        1
    }
}
