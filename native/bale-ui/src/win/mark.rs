//! BaleLoadingMark drawn with the compositor: the outlined square and its three bands (crate::signin::loading_mark),
//! animated off the UI thread. With animations off (UISettings) the bands stand full and still, as the XAML mark's do.

use std::time::Duration;

use windows::UI::Composition::{AnimationIterationBehavior, ContainerVisual};
use windows::UI::ViewManagement::UISettings;
use windows_core::{Result, h};
use windows_numerics::{Vector2, Vector3};

use super::gfx::{Graphics, point};
use crate::layout::color;
use crate::signin::{
    MARK_FADE, MARK_INK_OUTLINE, MARK_MS, MARK_OUTLINE, loading_mark, mark_band_keys,
};

/// A mark `size` pixels square with a `line`-pixel outline; `unit` is the layout unit in pixels. `ink` colours the
/// bands; `dark` marks the QR's mark, whose outline takes the ink's colour instead of white.
pub(super) fn draw(
    gfx: &Graphics,
    size: f32,
    line: f32,
    unit: f32,
    ink: u32,
    dark: bool,
) -> Result<ContainerVisual> {
    let compositor = &gfx.compositor;
    let shape = loading_mark(size, line, unit);
    let mark = compositor.CreateContainerVisual()?;
    mark.SetSize(Vector2 { X: size, Y: size })?;
    let outline = if dark {
        color::with_alpha(ink, MARK_INK_OUTLINE)
    } else {
        color::with_alpha(color::PRIMARY, MARK_OUTLINE)
    };
    mark.Children()?.InsertAtTop(&gfx.outline_in(
        outline,
        size,
        size,
        shape.corner.round(),
        line.max(1.0).round(),
    )?)?;
    let bands = compositor.CreateContainerVisual()?;
    bands.SetSize(Vector2 { X: size, Y: size })?;
    let animated = UISettings::new()
        .and_then(|settings| settings.AnimationsEnabled())
        .unwrap_or(true);
    let duration: windows::Foundation::TimeSpan = Duration::from_millis(MARK_MS).into();
    let linear = compositor.CreateLinearEasingFunction()?;
    // SineEase EaseInOut.
    let sine = compositor.CreateCubicBezierEasingFunction(
        Vector2 { X: 0.37, Y: 0.0 },
        Vector2 { X: 0.63, Y: 1.0 },
    )?;
    for (i, b) in shape.bands.iter().enumerate() {
        let (x, y, w, hgt) = (
            b[0].round(),
            b[1].round(),
            b[2].round(),
            b[3].round().max(1.0),
        );
        let band = gfx.fill(ink, w, hgt)?;
        band.SetClip(&gfx.rounded_clip(w, hgt, hgt / 2.0)?)?;
        band.SetOffset(point(x, y))?;
        if animated {
            // ScaleX from the band's left edge: empty until its start, full by its end, full to the loop's end.
            let (start, full) = mark_band_keys(i);
            let fill = compositor.CreateScalarKeyFrameAnimation()?;
            fill.InsertKeyFrameWithEasingFunction(0.0, 0.0, &linear)?;
            if start > 0.0 {
                fill.InsertKeyFrameWithEasingFunction(start, 0.0, &linear)?;
            }
            fill.InsertKeyFrameWithEasingFunction(full.min(1.0), 1.0, &sine)?;
            fill.InsertKeyFrameWithEasingFunction(1.0, 1.0, &linear)?;
            fill.SetDuration(duration)?;
            fill.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
            band.SetCenterPoint(Vector3 {
                X: 0.0,
                Y: 0.0,
                Z: 0.0,
            })?;
            band.StartAnimation(h!("Scale.X"), &fill)?;
        }
        bands.Children()?.InsertAtTop(&band)?;
    }
    if animated {
        let fade = compositor.CreateScalarKeyFrameAnimation()?;
        fade.InsertKeyFrameWithEasingFunction(0.0, 1.0, &linear)?;
        fade.InsertKeyFrameWithEasingFunction(MARK_FADE.0, 1.0, &linear)?;
        fade.InsertKeyFrameWithEasingFunction(MARK_FADE.1, 0.0, &linear)?;
        fade.InsertKeyFrameWithEasingFunction(1.0, 0.0, &linear)?;
        fade.SetDuration(duration)?;
        fade.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
        bands.StartAnimation(h!("Opacity"), &fade)?;
    }
    mark.Children()?.InsertAtTop(&bands)?;
    Ok(mark)
}
