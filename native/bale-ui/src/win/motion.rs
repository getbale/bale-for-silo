//! Key-frame animations, which the compositor runs off the UI thread. An animation has only an end key frame, so it
//! starts from the value on screen: a new target retargets a running slide without a jump. With the system's animations
//! off every change happens at once.

use std::time::Duration;

use windows::Foundation::TypedEventHandler;
use windows::UI::Composition::{
    AnimationIterationBehavior, CompositionBatchTypes, CompositionEasingFunction,
    CompositionRoundedRectangleGeometry, CompositionScopedBatch, Compositor, Visual,
};
use windows::UI::ViewManagement::UISettings;
use windows_core::{HSTRING, Interface, Result, h};
use windows_numerics::{Vector2, Vector3};

pub struct Motion {
    compositor: Compositor,
    ease_out: CompositionEasingFunction,
    /// The system's animations are on.
    animated: bool,
}

impl Motion {
    pub fn new(compositor: &Compositor) -> Result<Self> {
        // Ease-out cubic (TM-2).
        let ease_out = compositor.CreateCubicBezierEasingFunction(
            Vector2 { X: 0.215, Y: 0.61 },
            Vector2 { X: 0.355, Y: 1.0 },
        )?;
        Ok(Self {
            compositor: compositor.clone(),
            ease_out: ease_out.cast()?,
            animated: UISettings::new()
                .and_then(|settings| settings.AnimationsEnabled())
                .unwrap_or(true),
        })
    }

    pub fn is_animated(&self) -> bool {
        self.animated
    }

    /// Composition refuses a duration under 1 ms; "at once" is 1 ms.
    fn duration(&self, ms: u64) -> Duration {
        Duration::from_millis(if self.animated { ms.max(1) } else { 1 })
    }

    pub fn slide_x(&self, visual: &Visual, to: f32, ms: u64) -> Result<()> {
        self.animate(visual, h!("Offset.X"), to, ms)
    }

    pub fn slide_y(&self, visual: &Visual, to: f32, ms: u64) -> Result<()> {
        self.animate(visual, h!("Offset.Y"), to, ms)
    }

    /// Scales `visual` evenly to `to` around its centre point.
    pub fn scale_to(&self, visual: &Visual, to: f32, ms: u64) -> Result<()> {
        self.animate(visual, h!("Scale.X"), to, ms)?;
        self.animate(visual, h!("Scale.Y"), to, ms)
    }

    pub fn fade(&self, visual: &Visual, to: f32, ms: u64) -> Result<()> {
        self.animate(visual, h!("Opacity"), to, ms)
    }

    fn animate(&self, visual: &Visual, property: &HSTRING, to: f32, ms: u64) -> Result<()> {
        let animation = self.compositor.CreateScalarKeyFrameAnimation()?;
        animation.InsertKeyFrameWithEasingFunction(1.0, to, &self.ease_out)?;
        animation.SetDuration(self.duration(ms).into())?;
        visual.StartAnimation(property, &animation)
    }

    /// Grows or shrinks a rounded shape: a clip's edge, an outline.
    pub fn resize(
        &self,
        shape: &CompositionRoundedRectangleGeometry,
        to: Vector2,
        ms: u64,
    ) -> Result<()> {
        let animation = self.compositor.CreateVector2KeyFrameAnimation()?;
        animation.InsertKeyFrameWithEasingFunction(1.0, to, &self.ease_out)?;
        animation.SetDuration(self.duration(ms).into())?;
        shape.StartAnimation(h!("Size"), &animation)
    }

    /// Presses `visual` in and out around its centre.
    pub fn pulse(&self, visual: &Visual, size: Vector2, ms: u64) -> Result<()> {
        visual.SetCenterPoint(Vector3 {
            X: size.X / 2.0,
            Y: size.Y / 2.0,
            Z: 0.0,
        })?;
        let animation = self.compositor.CreateVector3KeyFrameAnimation()?;
        let at = |s: f32| Vector3 { X: s, Y: s, Z: 1.0 };
        animation.InsertKeyFrameWithEasingFunction(0.5, at(0.95), &self.ease_out)?;
        animation.InsertKeyFrameWithEasingFunction(1.0, at(1.0), &self.ease_out)?;
        animation.SetDuration(self.duration(ms * 2).into())?;
        visual.StartAnimation(h!("Scale"), &animation)
    }

    /// Blinks `visual`, starting shown.
    pub fn blink(&self, visual: &Visual) -> Result<()> {
        let animation = self.compositor.CreateScalarKeyFrameAnimation()?;
        let steady = self.compositor.CreateLinearEasingFunction()?;
        for (at, opacity) in [(0.0, 1.0), (0.5, 1.0), (0.501, 0.0), (1.0, 0.0)] {
            animation.InsertKeyFrameWithEasingFunction(at, opacity, &steady)?;
        }
        animation.SetDuration(Duration::from_millis(1060).into())?;
        animation.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
        visual.StartAnimation(h!("Opacity"), &animation)
    }

    /// Hides what [`Self::blink`] blinks.
    pub fn stop_blink(&self, visual: &Visual) -> Result<()> {
        visual.StopAnimation(h!("Opacity"))?;
        visual.SetOpacity(0.0)
    }

    /// Runs `start`, then `done` on the UI thread once the animations it started have ended or been replaced. The
    /// caller keeps the batch until then.
    pub fn batch(
        &self,
        start: impl FnOnce() -> Result<()>,
        done: impl Fn() + Send + 'static,
    ) -> Result<CompositionScopedBatch> {
        let batch = self
            .compositor
            .CreateScopedBatch(CompositionBatchTypes::Animation)?;
        batch.Completed(&TypedEventHandler::new(move |_, _| {
            done();
            Ok(())
        }))?;
        let started = start();
        // Always ended, or every later animation would join it.
        batch.End()?;
        started.map(|()| batch)
    }
}
