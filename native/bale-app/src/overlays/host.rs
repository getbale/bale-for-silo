//! What the host and the layer say to each other. The same samples hold both to it (`tests/data/overlays.json`,
//! OverlayTests.cs).

use serde::{Deserialize, Serialize};

use crate::host::ToastKind;

/// What the host asks of the layer, or tells it; what has no form as JSON comes from the window (`window/`).
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case", deny_unknown_fields)]
pub enum Ask {
    /// The window's size, and how many pixels a unit of it is.
    Window { width: f32, height: f32, scale: f32 },
    /// The app is suspended, or it is back.
    #[serde(skip_deserializing)]
    Power { is_on: bool },
    /// Say something that needs no answer. The number that comes back is the toast's.
    #[serde(skip_deserializing)]
    Toast {
        title: String,
        detail: Option<String>,
        kind: ToastKind,
    },
    /// 1 while this toast is the one that shows.
    IsShowing { toast: u64 },
    /// Take this toast away, if it is still there.
    HideToast { toast: u64 },
    /// 1 while something over the page has the keys.
    #[serde(skip_deserializing)]
    IsOpen,
    /// Back that came without a key, such as a TV remote's. 1: what is open took it.
    #[serde(skip_deserializing)]
    Back,
    /// The host's focus came to the layer or left it.
    #[serde(skip_deserializing)]
    HasFocus { has_focus: bool },
    /// No dialog opens from now on, for the debug server.
    #[cfg(any(test, feature = "debug-probes"))]
    #[serde(skip_deserializing)]
    FailDialogs { is_on: bool },
    /// Say this as what became of a card's menu on the page on screen, for the debug server.
    #[cfg(any(test, feature = "debug-probes"))]
    #[serde(skip_deserializing)]
    CardStatus { text: String },
}

/// What the layer tells the host.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "tell", rename_all = "snake_case")]
pub enum Tell {
    /// Something is about to open: say at once how large the window is ([`Ask::Window`]).
    Look,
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
}
