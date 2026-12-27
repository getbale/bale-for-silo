//! What the host and the layer say to each other. The same samples hold both to it (`tests/data/overlays.json`,
//! OverlayTests.cs).

use serde::{Deserialize, Serialize};

use super::dialogs::Answer;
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
    /// Ask whether to leave Bale. The number that comes back is the question's ([`Tell::Answer`]); 0 while it is open.
    Leave,
    /// Ask whether to sign out, in the same way.
    SignOut {
        title: String,
        text: String,
        confirm: String,
    },
    /// The page that this question was for is gone: it closes without an answer.
    CloseQuestion { number: u64 },
    /// 1 while something over the page has the keys.
    IsOpen,
    /// Back that came without a key, such as a TV remote's. 1: what is open took it.
    Back,
    /// The host's focus came to the layer or left it.
    HasFocus { has_focus: bool },
    /// The answer to [`Tell::MakeCode`]; without one there can be none of that address.
    Code { number: u64, svg: Option<String> },
    /// The answer to [`Tell::OpenLink`]: whether a browser took it.
    LinkOpened { number: u64, is_opened: bool },
    /// No dialog opens from now on, for the debug server.
    #[cfg(any(test, feature = "debug-probes"))]
    FailDialogs { is_on: bool },
    /// Say this as what became of a card's menu on the page on screen, for the debug server.
    #[cfg(any(test, feature = "debug-probes"))]
    CardStatus { text: String },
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
    /// A screen reader reads this: at once when it is urgent, else when it has nothing else to say. Empty: there is nothing
    /// any more.
    Announce { text: String, is_urgent: bool },
    /// The layer has every key from now on, under this name for a screen reader: its place in the window takes the focus.
    TakeFocus { name: String },
    /// What had the focus before has it again. The drawing is still there.
    GiveFocusBack,
    /// Nothing over the page has the keys any more.
    Closed,
    /// A screen reader reads what has focus in the drawing.
    Focused { index: usize, name: String },
    /// The answer to a question of the host.
    Answer { number: u64, answer: Answer },
    /// Make a QR code of this address, at once ([`Ask::Code`]).
    MakeCode { number: u64, address: String },
    /// Give this link to a browser ([`Ask::LinkOpened`]).
    OpenLink { number: u64, address: String },
}
