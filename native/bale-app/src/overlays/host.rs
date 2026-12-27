//! What the host and the layer say to each other. The same samples hold both to it (`tests/data/overlays.json`,
//! OverlayTests.cs).

use serde::{Deserialize, Serialize};

use crate::host::ToastKind;

/// What the host asks of the layer, or tells it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case", deny_unknown_fields)]
pub enum Ask {
    /// The window's size, and how many pixels a unit of it is.
    Window { width: f32, height: f32, scale: f32 },
    /// The viewer's accent, as ARGB.
    Accent { accent: u32 },
    /// The app is suspended, or it is back.
    Power { is_on: bool },
    /// Say something that needs no answer. The number that comes back is the toast's.
    Toast {
        title: String,
        detail: Option<String>,
        kind: ToastKind,
    },
    /// The answer to [`Tell::FindRoom`]; without a room there is no bar.
    Room { toast: u64, room: Option<Room> },
    /// 1 while this toast is the one that shows.
    IsShowing { toast: u64 },
    /// Take this toast away, if it is still there.
    HideToast { toast: u64 },
}

/// The room beside a bar over the page, in the window's units.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Room {
    pub bar: Bar,
    /// The bar's rightmost control: left, top, width and height.
    pub control: [f32; 4],
    /// The leftmost that something beside it may reach.
    pub limit: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Bar {
    /// The shell's.
    Shell,
    /// The one with Back, over a page that covers the shell.
    Back,
}

/// What the layer tells the host.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "tell", rename_all = "snake_case")]
pub enum Tell {
    /// Something is about to open: say at once how large the window is ([`Ask::Window`]), and the viewer's accent
    /// ([`Ask::Accent`]).
    Look,
    /// Say at once where the page's bar has room ([`Ask::Room`]).
    FindRoom { toast: u64 },
    /// A screen reader reads this; empty: there is nothing any more.
    Announce { text: String },
}
