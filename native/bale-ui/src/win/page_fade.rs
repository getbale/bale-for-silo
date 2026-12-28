//! One page fading into another (behavior-spec TM-6): the compositor runs it, off the UI thread.

use std::time::Duration;

use windows::Foundation::TypedEventHandler;
use windows::UI::Composition::{
    CompositionBatchTypes, CompositionEasingFunction, CompositionScopedBatch, Compositor, Visual,
};
use windows_core::{Interface, Result, h};
use windows_numerics::Vector2;

const FADE: Duration = Duration::from_millis(300);

/// Fades `incoming` in and `outgoing` out at the same time, and runs `done` on this thread afterwards, also when something
/// else ended the animations. The caller keeps the batch until then.
pub fn start(
    compositor: &Compositor,
    incoming: Option<&Visual>,
    outgoing: Option<&Visual>,
    done: impl Fn() + Send + 'static,
) -> Result<CompositionScopedBatch> {
    // FastOutSlowInEasing.
    let easing = compositor
        .CreateCubicBezierEasingFunction(Vector2 { X: 0.4, Y: 0.0 }, Vector2 { X: 0.2, Y: 1.0 })?
        .cast()?;
    let batch = compositor.CreateScopedBatch(CompositionBatchTypes::Animation)?;
    batch.Completed(&TypedEventHandler::new(move |_, _| {
        done();
        Ok(())
    }))?;
    let animate = || {
        fade(compositor, incoming, (0.0, 1.0), &easing)?;
        fade(compositor, outgoing, (1.0, 0.0), &easing)
    };
    let started = animate();
    // Always ended, or every later animation would join it.
    batch.End()?;
    started.map(|()| batch)
}

fn fade(
    compositor: &Compositor,
    visual: Option<&Visual>,
    (from, to): (f32, f32),
    easing: &CompositionEasingFunction,
) -> Result<()> {
    let Some(visual) = visual else {
        return Ok(());
    };
    let animation = compositor.CreateScalarKeyFrameAnimation()?;
    animation.InsertKeyFrame(0.0, from)?;
    animation.InsertKeyFrameWithEasingFunction(1.0, to, easing)?;
    animation.SetDuration(FADE.into())?;
    visual.StartAnimation(h!("Opacity"), &animation)
}

/// Shows `visual` as it is from now on, whatever was fading it.
pub fn set(visual: &Visual, opacity: f32) -> Result<()> {
    visual.StopAnimation(h!("Opacity"))?;
    visual.SetOpacity(opacity)
}
