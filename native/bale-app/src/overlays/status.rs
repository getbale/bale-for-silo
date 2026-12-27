//! The line near the bottom of the window that says what became of a card menu: its flags couldn't be read, or the server
//! refused the change. It never has the focus or a key, and goes with the page.

use std::time::Duration;

use super::open::Asker;
use super::{Step, Timer, Window};

const SHOWN: Duration = Duration::from_secs(5);

#[derive(Default)]
pub struct Status {
    shown: Option<Shown>,
}

struct Shown {
    number: u64,
    asker: Asker,
    text: String,
}

impl Status {
    pub(super) fn show(
        &mut self,
        number: u64,
        asker: Asker,
        text: String,
        window: Option<Window>,
    ) -> Vec<Step> {
        self.shown = Some(Shown {
            number,
            asker,
            text: text.clone(),
        });
        let mut steps = self.draw(window);
        steps.push(Step::Announce {
            text,
            is_urgent: true,
        });
        steps.push(Step::Wait {
            timer: Timer::Status,
            ticket: number,
            after: SHOWN,
        });
        steps
    }

    /// As it is in a window of this size.
    pub(super) fn draw(&self, window: Option<Window>) -> Vec<Step> {
        let shown = self.shown.as_ref().zip(window);
        let draw = shown.map(|(shown, window)| Step::DrawStatus {
            text: shown.text.clone(),
            window,
        });
        draw.into_iter().collect()
    }

    pub(super) fn time_up(&mut self, number: u64) -> Vec<Step> {
        if self
            .shown
            .as_ref()
            .is_some_and(|shown| shown.number == number)
        {
            self.clear()
        } else {
            Vec::new()
        }
    }

    pub(super) fn asker_left(&mut self, asker: Asker) -> Vec<Step> {
        if self
            .shown
            .as_ref()
            .is_some_and(|shown| shown.asker == asker)
        {
            self.clear()
        } else {
            Vec::new()
        }
    }

    pub(super) fn clear(&mut self) -> Vec<Step> {
        if self.shown.take().is_none() {
            return Vec::new();
        }
        let nothing = Step::Announce {
            text: String::new(),
            is_urgent: false,
        };
        vec![nothing, Step::ClearStatus]
    }

    #[cfg(any(test, feature = "debug-probes"))]
    pub(super) fn text(&self) -> Option<&str> {
        Some(self.shown.as_ref()?.text.as_str())
    }
}
