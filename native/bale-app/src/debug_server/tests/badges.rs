//! `overlays`: where the badges' look comes from, and what a badge measures.

use bale_core::card_overlay::{CardOverlayPreferencesData, FromResponsesArgs, from_responses};
use serde_json::json;
use serde_json::value::to_raw_value;

use super::*;

fn on(badges: Option<CardOverlayPreferencesData>) -> Fake {
    Fake {
        stage: RefCell::new(FakeStage {
            badges,
            ..FakeStage::on_page("home")
        }),
        ..Fake::default()
    }
}

#[test]
fn badges_nobody_has_read_yet_are_pending() {
    let answer = ask(&on(None), "GET /overlays");
    assert_eq!(answer, said(OK, "overlays source=pending\n"));
}

#[test]
fn bale_s_own_badges_have_no_document() {
    let own = from_responses(&FromResponsesArgs {
        effective: None,
        config: None,
    });
    let size = "scale=0.5 font=5 weight=600 tracking=0.025 line=5 height=8 pad=4x1 border=0.5 gap=2 inset=4 radius=4\n";
    let expected = format!(
        "overlays source=built-in enabled=True preset=classic\ndocument=null\nposter width=92.5 {size}wide width=201 {size}"
    );
    assert_eq!(
        ask(&on(Some(own)), "GET /overlays"),
        said(OK, expected.as_str())
    );
}

/// The document comes as the server has it, and the sizes have the decimals they need and no more. The style's size counts for the
/// text and what is around it, not for the corner nor the distance to the card's edge.
#[test]
fn a_profile_s_badges_come_with_their_document() {
    let document = json!({"version": 2, "preset": "minimal", "style": {"size": 1.1}});
    let effective = json!({"items": [
        {"key": "ui.card_overlays", "value": document},
        {"key": "ui.card_overlays_enabled", "value": false},
    ]});
    let chosen = from_responses(&FromResponsesArgs {
        effective: Some(to_raw_value(&effective).unwrap()),
        config: None,
    });
    let (status, text) = ask(&on(Some(chosen)), "GET /overlays");
    assert_eq!(status, OK);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(
        lines[..2],
        [
            "overlays source=profile enabled=False preset=minimal",
            &format!("document={document}")
        ]
    );
    assert_eq!(
        lines[2],
        "poster width=92.5 scale=0.5 font=4.95 weight=600 tracking=0.1 line=4.95 height=4.95 pad=2.2x0 border=0 gap=1.1 inset=4 \
         radius=4"
    );
    assert_eq!(lines.len(), 4);
}

#[test]
fn the_badges_take_no_options() {
    let answer = ask(&on(None), "GET /overlays?x=1");
    assert_eq!(answer, said(BAD_REQUEST, "usage: GET /overlays\n"));
}
