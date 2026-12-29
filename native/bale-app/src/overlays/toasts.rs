//! The one toast (ui-components.md B.3 item 6): a short message that needs no answer. It outlives the page that it comes
//! from: the viewer reads on the next one why the player closed. It never has the focus or a key.

use std::time::Duration;

use ui::toast::{Anchor, Content, FADE_MS, Kind, SHOWN_MS};

use super::{Step, Timer, Window};
use crate::host::ToastKind;

#[derive(Clone, Debug, PartialEq)]
pub struct Toast {
    pub title: String,
    pub detail: Option<String>,
    pub kind: ToastKind,
}

/// The room beside a bar over the page, in the window's units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    pub bar: Bar,
    /// The bar's rightmost control: left, top, width and height.
    pub control: [f32; 4],
    /// The leftmost that something beside it may reach.
    pub limit: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bar {
    /// The shell's.
    Shell,
    /// The one with Back, over a page that covers the shell.
    Back,
}

#[derive(Default)]
pub struct Toasts {
    shown: Option<Shown>,
}

struct Shown {
    number: u64,
    toast: Toast,
    room: Option<Room>,
}

/// TM-17, with both fades. The drawing fades by itself; this only ends the state.
fn lifetime() -> Duration {
    Duration::from_millis((FADE_MS + SHOWN_MS + FADE_MS) as u64)
}

impl Toasts {
    pub fn is_empty(&self) -> bool {
        self.shown.is_none()
    }

    pub fn is_showing(&self, number: u64) -> bool {
        self.shown
            .as_ref()
            .is_some_and(|shown| shown.number == number)
    }

    /// Without a title there is nothing to say: the toast that shows stays.
    pub fn ask(&mut self, number: u64, mut toast: Toast) -> Vec<Step> {
        if toast.title.is_empty() {
            return Vec::new();
        }
        toast.detail = toast.detail.filter(|detail| !detail.is_empty());
        self.shown = Some(Shown {
            number,
            toast,
            room: None,
        });
        vec![Step::FindRoom { toast: number }]
    }

    /// Draws it, now that the place is known.
    pub fn place(
        &mut self,
        number: u64,
        room: Option<Room>,
        window: Window,
        accent: u32,
    ) -> Vec<Step> {
        let Some(shown) = self.shown.as_mut().filter(|shown| shown.number == number) else {
            return Vec::new();
        };
        shown.room = room;
        let Toast {
            title,
            detail,
            kind,
        } = shown.toast.clone();
        let content = Content {
            window: (window.width, window.height),
            title,
            detail,
            kind: match kind {
                ToastKind::Done => Kind::Done,
                ToastKind::Info => Kind::Info,
            },
            mark: accent,
            anchor: room.map_or(Anchor::Corner, |Room { control, limit, .. }| Anchor::Bar {
                control,
                limit,
            }),
        };
        vec![Step::DrawToast {
            toast: number,
            content: Box::new(content),
            scale: window.scale,
        }]
    }

    pub fn drawn(&mut self, number: u64, is_drawn: bool) -> Vec<Step> {
        if !is_drawn {
            return self.hide(number);
        }
        let Some(shown) = self.shown.as_ref().filter(|shown| shown.number == number) else {
            return Vec::new();
        };
        let Toast { title, detail, .. } = &shown.toast;
        let text = match detail {
            Some(detail) => format!("{title}. {detail}"),
            None => title.clone(),
        };
        vec![
            Step::Announce {
                text,
                is_urgent: false,
            },
            Step::Wait {
                timer: Timer::Toast,
                ticket: number,
                after: lifetime(),
            },
        ]
    }

    pub fn hide(&mut self, number: u64) -> Vec<Step> {
        if !self.is_showing(number) {
            return Vec::new();
        }
        self.shown = None;
        let text = String::new();
        let is_urgent = false;
        vec![Step::Announce { text, is_urgent }, Step::ClearToast]
    }

    #[cfg(any(test, feature = "debug-probes"))]
    pub fn shown(&self) -> Option<(&Toast, &'static str)> {
        let shown = self.shown.as_ref()?;
        let place = match shown.room {
            Some(Room { bar, .. }) => match bar {
                Bar::Shell => "bar",
                Bar::Back => "back",
            },
            None => "corner",
        };
        Some((&shown.toast, place))
    }
}
