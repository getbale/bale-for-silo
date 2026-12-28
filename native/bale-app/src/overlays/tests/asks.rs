//! What the host and the layer say to each other.

use crate::overlays::host::{Ask, Tell};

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
    vec![Ask::Window {
        width: 960.0,
        height: 540.0,
        scale: 2.0,
    }]
}

fn told() -> Vec<Tell> {
    vec![
        Tell::Look,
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
    ]
}
