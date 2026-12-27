//! When a wait shows (PlayerSpinnerVisibility.kt): not before it has lasted a moment, and then for a moment at least.

const DELAY_MS: i64 = 500;
const LEAST_MS: i64 = 500;

#[derive(Debug, Default)]
pub struct Spinner {
    waits_since: Option<i64>,
    shown_at: i64,
    is_visible: bool,
}

impl Spinner {
    pub fn is_visible(&self) -> bool {
        self.is_visible
    }

    pub fn update(&mut self, waits: bool, now_ms: i64) -> bool {
        if waits {
            let since = *self.waits_since.get_or_insert(now_ms);
            if !self.is_visible && now_ms - since >= DELAY_MS {
                self.is_visible = true;
                self.shown_at = now_ms;
            }
        } else {
            self.waits_since = None;
            if self.is_visible && now_ms - self.shown_at >= LEAST_MS {
                self.is_visible = false;
            }
        }
        self.is_visible
    }
}
