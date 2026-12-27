//! What the host and the layer say to each other.

use super::*;
use crate::host::ToastKind;
use crate::overlays::host::{Ask, Bar, Room, Tell};

/// The .NET tests hold the host to the same samples (OverlayTests).
#[test]
fn the_host_and_the_layer_understand_each_other() {
    #[derive(serde::Deserialize)]
    struct Samples {
        asks: Vec<serde_json::Value>,
        tells: Vec<serde_json::Value>,
    }
    let samples = include_str!("../../../tests/data/overlays.json");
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
        Ask::Leave,
        Ask::SignOut {
            title: "Sign out of viewer?".into(),
            text: "You can sign in again.".into(),
            confirm: "Sign out".into(),
        },
        Ask::CloseQuestion { number: 4 },
        Ask::IsOpen,
        Ask::Back,
        Ask::HasFocus { has_focus: true },
        Ask::Code {
            number: 4,
            svg: Some("<svg/>".into()),
        },
        Ask::Code {
            number: 4,
            svg: None,
        },
        Ask::LinkOpened {
            number: 4,
            is_opened: true,
        },
        Ask::FailDialogs { is_on: true },
        Ask::CardStatus {
            text: "Couldn't update that.".into(),
        },
    ]
}

fn told() -> Vec<Tell> {
    vec![
        Tell::Look,
        Tell::FindRoom { toast: 3 },
        Tell::Announce {
            text: "Request sent. Soon".into(),
            is_urgent: false,
        },
        Tell::TakeFocus {
            name: "Leave Bale?".into(),
        },
        Tell::GiveFocusBack,
        Tell::Closed,
        Tell::Focused {
            index: 1,
            name: "Leave".into(),
        },
        Tell::Answer {
            number: 4,
            answer: Answer::Confirmed,
        },
        Tell::Answer {
            number: 4,
            answer: Answer::Dismissed,
        },
        Tell::MakeCode {
            number: 4,
            address: "https://example.org/privacy".into(),
        },
        Tell::OpenLink {
            number: 4,
            address: "https://example.org/privacy".into(),
        },
    ]
}
