//! Settings › Accessibility › High contrast. UI thread.

use std::cell::OnceCell;

use ui::win::UiThread;
use windows::Foundation::TypedEventHandler;
use windows::UI::ViewManagement::{AccessibilitySettings, UIElementType, UISettings};

thread_local! {
    /// Windows tells of a change as long as this lives.
    static SETTINGS: OnceCell<AccessibilitySettings> = const { OnceCell::new() };
}

/// Does something with the settings, which are the UI thread's.
fn with_settings<T>(
    work: impl FnOnce(&AccessibilitySettings) -> windows_core::Result<T>,
) -> windows_core::Result<T> {
    SETTINGS.with(|settings| match settings.get() {
        Some(settings) => work(settings),
        None => {
            let made = AccessibilitySettings::new()?;
            work(settings.get_or_init(|| made))
        }
    })
}

/// None: high contrast is off.
pub fn text_colour() -> windows_core::Result<Option<u32>> {
    if !with_settings(AccessibilitySettings::HighContrast)? {
        return Ok(None);
    }
    let color = UISettings::new()?.UIElementColor(UIElementType::WindowText)?;
    Ok(Some(u32::from_be_bytes([
        color.A, color.R, color.G, color.B,
    ])))
}

pub fn watch(ui: UiThread, changed: Box<dyn Fn() + Send + Sync>) -> windows_core::Result<()> {
    let changed = std::sync::Arc::new(changed);
    let handler = TypedEventHandler::new(move |_, _| {
        let changed = std::sync::Arc::clone(&changed);
        // The colours are the new ones once this event is over.
        ui.post(move || changed());
        Ok(())
    });
    with_settings(|settings| settings.HighContrastChanged(&handler)).map(drop)
}
