//! The layer as its runtime sees it.

mod toasts;

use super::host::{Ask, Tell};
use super::*;

const WINDOW: Window = Window {
    width: 960.0,
    height: 540.0,
    scale: 2.0,
};
const ACCENT: u32 = 0xFF4C_AF50;

/// A layer in its window.
fn layer() -> Overlays {
    let mut layer = Overlays::default();
    assert_eq!(layer.step(Event::Window(WINDOW)), []);
    assert_eq!(layer.step(Event::Accent(ACCENT)), []);
    layer
}

/// The .NET tests hold the host to the same samples (OverlayTests).
#[test]
fn the_host_and_the_layer_understand_each_other() {
    #[derive(serde::Deserialize)]
    struct Samples {
        asks: Vec<serde_json::Value>,
        tells: Vec<serde_json::Value>,
    }
    let samples = include_str!("../../tests/data/overlays.json");
    let Samples { asks, tells } = serde_json::from_str(samples).unwrap();
    let asks: Vec<Ask> = asks
        .into_iter()
        .map(|ask| serde_json::from_value(ask).unwrap())
        .collect();
    assert_eq!(asks, asked());
    let told: Vec<_> = told()
        .iter()
        .map(|tell| serde_json::to_value(tell).unwrap())
        .collect();
    assert_eq!(told, tells);
}

fn asked() -> Vec<Ask> {
    use super::host::{Bar, Room};
    use crate::host::ToastKind;
    vec![
        Ask::Window {
            width: 960.0,
            height: 540.0,
            scale: 2.0,
        },
        Ask::Accent {
            accent: 0xFF4C_AF50,
        },
        Ask::Power { is_on: false },
        Ask::Toast {
            title: "Request sent".into(),
            detail: Some("Soon".into()),
            kind: ToastKind::Done,
        },
        Ask::Toast {
            title: "Playback ended".into(),
            detail: None,
            kind: ToastKind::Info,
        },
        Ask::Room {
            toast: 3,
            room: Some(Room {
                bar: Bar::Shell,
                control: [881.0, 27.0, 28.0, 28.0],
                limit: 590.5,
            }),
        },
        Ask::Room {
            toast: 3,
            room: None,
        },
        Ask::IsShowing { toast: 3 },
        Ask::HideToast { toast: 3 },
    ]
}

fn told() -> Vec<Tell> {
    vec![
        Tell::Look,
        Tell::FindRoom { toast: 3 },
        Tell::Announce {
            text: "Request sent. Soon".into(),
        },
    ]
}
