//! The pill that offers another quality.

use bale_core::buffering::{Notice, Pill, PillKind};
use serde_json::{Value, json};
use ui::overlay::Piece;

use super::visit::*;
use crate::player_face::buffering_pill::{KEEP, heading, notice_text, primary_label};
use crate::player_face::facts::Facts;

pub fn prompt() -> Pill {
    Pill {
        kind: PillKind::Prompt,
        deadline_ms: Some(110_000),
        remaining_ms: 10_000,
    }
}

fn undo() -> Pill {
    Pill {
        kind: PillKind::Undo,
        ..prompt()
    }
}

fn fill(visit: &Visit) -> (f32, f32) {
    let mut pieces = visit.screen.overlay.iter().flatten();
    let fill = pieces.find_map(|piece| match piece {
        Piece::Fill(fill) => Some((fill.from, fill.ms)),
        _ => None,
    });
    fill.expect("the pill has a countdown")
}

#[test]
fn it_comes_with_the_focus_and_its_buttons_answer() {
    let mut visit = Visit::plays(&film());
    visit.quality_pill(Some(prompt()));
    assert_eq!(visit.take_deeds(), ["log buffering pill prompt"]);
    assert_eq!(
        visit.screen.texts(),
        ["Playback keeps buffering", "Lower quality", "Keep quality"]
    );
    assert_eq!(visit.said(), "Lower quality");
    // Up stays; Left and Right walk the two.
    visit.tap(UP);
    assert_eq!(visit.said(), "Lower quality");
    visit.tap(RIGHT);
    assert_eq!(visit.said(), "Keep quality");
    visit.tap(ENTER);
    assert_eq!(visit.take_deeds(), ["pill Keep"]);
    visit.tap(LEFT);
    visit.key(ENTER, true, true);
    visit.key(ENTER, true, false);
    assert_eq!(visit.take_deeds(), ["pill Primary"]);
    visit.back();
    assert_eq!(visit.take_deeds(), ["pill Back"]);
}

#[test]
fn the_offer_of_the_old_quality_has_one_button() {
    let mut visit = Visit::plays(&film());
    visit.quality_pill(Some(undo()));
    assert_eq!(visit.take_deeds(), ["log buffering pill undo"]);
    assert_eq!(
        visit.screen.texts(),
        ["Quality lowered to stop buffering", "Restore quality"]
    );
    visit.tap(RIGHT);
    assert_eq!(visit.said(), "Restore quality");
}

#[test]
fn its_countdown_runs_on_the_drawing_and_stops_when_it_is_told() {
    let mut visit = Visit::plays(&film());
    visit.quality_pill(Some(prompt()));
    assert_eq!(fill(&visit), (1.0, 10_000.0));
    let sent = visit.screen.sent;
    visit.facts.now_ms += 4000;
    visit.with(|face, now| face.quality_pill(Some(prompt()), now));
    assert_eq!(visit.screen.sent, sent);
    // It is frozen, with what is left of it.
    let frozen = Pill {
        deadline_ms: None,
        remaining_ms: 6000,
        ..prompt()
    };
    visit.with(|face, now| face.quality_pill(Some(frozen), now));
    assert_eq!(fill(&visit), (0.6, 0.0));
}

#[test]
fn down_brings_the_controls_and_the_pill_takes_the_focus_back_when_they_go() {
    let mut visit = Visit::plays(&film());
    visit.quality_pill(Some(prompt()));
    visit.tap(DOWN);
    assert!(visit.screen.are_controls_shown);
    assert_eq!(visit.said(), "Pause");
    visit.wait(5000);
    assert!(!visit.screen.are_controls_shown);
    assert_eq!(visit.said(), "Lower quality");
}

#[test]
fn a_scrub_keeps_the_focus() {
    let mut visit = Visit::plays(&film());
    visit.tap(ENTER);
    visit.tap(UP);
    visit.tap(RIGHT);
    visit.quality_pill(Some(prompt()));
    assert_eq!(visit.said(), "Timeline");
}

#[test]
fn when_it_goes_the_focus_goes_to_the_controls_or_the_page() {
    let mut visit = Visit::plays(&film());
    visit.quality_pill(Some(prompt()));
    visit.take();
    visit.with(|face, now| face.quality_pill(None, now));
    assert!(visit.take().contains(&"focus page".to_owned()));
    assert!(visit.screen.texts().is_empty());

    visit.tap(ENTER);
    visit.quality_pill(Some(prompt()));
    assert_eq!(visit.said(), "Lower quality");
    visit.with(|face, now| face.quality_pill(None, now));
    assert_eq!(visit.said(), "Pause");
}

#[test]
fn what_outranks_it_is_told() {
    let mut visit = Visit::plays(&episode());
    assert!(!visit.wait(100));
    visit.set(Facts::ERROR, true);
    assert!(visit.wait(100));
    visit.set(Facts::ERROR, false);
    visit.facts.position = 40.0;
    assert!(visit.wait(100));
    visit.facts.position = 100.0;
    assert!(!visit.wait(100));
    visit.tap(PAD_MENU);
    assert!(visit.wait(100));
}

#[test]
fn a_notice_waits_until_nothing_covers_it() {
    for (notice, word, text) in [
        (
            Notice::Lowered,
            "lowered",
            "Quality lowered to stop buffering",
        ),
        (
            Notice::CantLower,
            "cant_lower",
            "Can't lower quality for this video",
        ),
    ] {
        let mut visit = Visit::plays(&film());
        visit.tap(PAD_MENU);
        visit.take();
        visit.with(|face, now| face.quality_changed(notice, now));
        visit.with(|face, now| face.quality_pill(None, now));
        assert_eq!(visit.take_deeds(), [format!("log buffering notice {word}")]);
        visit.back();
        visit.take();
        visit.set(Facts::NOTICE_SHOWS, true);
        visit.with(|face, now| face.quality_pill(None, now));
        assert!(visit.take_deeds().is_empty());
        visit.set(Facts::NOTICE_SHOWS, false);
        visit.with(|face, now| face.quality_pill(None, now));
        visit.with(|face, now| face.quality_pill(None, now));
        assert_eq!(visit.take_deeds(), [format!("toast {text}")]);
    }
}

/// Its words are the server's (schemas/buffering-quality/v1/vectors.json).
#[test]
fn its_words_are_those_of_the_spec() {
    let vectors: Value = serde_json::from_str(include_str!(
        "../../../../../tests/Bale.Core.Tests/Fixtures/buffering-quality-v1-vectors.json"
    ))
    .unwrap();
    assert_eq!(
        vectors["copy"],
        json!({
            "prompt_title": heading(PillKind::Prompt),
            "prompt_lower": primary_label(PillKind::Prompt),
            "prompt_keep": KEEP,
            "undo_caption": heading(PillKind::Undo),
            "undo_action": primary_label(PillKind::Undo),
            "lowered": notice_text(Notice::Lowered),
            "cant_lower": notice_text(Notice::CantLower),
        })
    );
}
