//! What is drawn, against drawing.json: what the player's C# drew with the same looks, text widths and sizes.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, LazyLock};

use bale_core::buffering::PillKind;
use bale_core::skip_markers::SkipPillKind;
use serde_json::{Map, Value, json};
use ui::overlay::Piece;
use ui::player_content::{Button, Content as Controls};
use ui::shelf::{Content, Info, Pill, Pills, Shelf, Stats, Tile};

use super::screen::Screen;
use super::visit::*;
use crate::player_face::feedback::Feedback;
use crate::player_face::focus::Focus;
use crate::player_face::pieces::stats::Pane;
use crate::player_face::pieces::{self, CardLook, FillRun, PillLook, SkipLook, WaitBar};
use crate::player_face::start_screen::StartLook;

static OLD: LazyLock<BTreeMap<String, Value>> =
    LazyLock::new(|| serde_json::from_str(include_str!("drawing.json")).unwrap());

const SMALL: (f64, f64) = (960.0, 540.0);
const ODD: (f64, f64) = (1283.4, 722.6);
const SIZES: [(&str, (f64, f64)); 2] = [("", SMALL), (" odd", ODD)];

/// The old model's words for a piece, with its numbers as the drawing keeps them.
fn words(piece: &Piece) -> Value {
    let nothing = [0.0; 4];
    match piece {
        Piece::SkipLift { y, animate } => {
            json!({ "kind": "skip_lift", "rect": [0.0, y, 0.0, 0.0], "animate": animate })
        }
        Piece::ArtworkText => json!({ "kind": "artwork_text", "rect": nothing }),
        Piece::StartShade(rect) => json!({ "kind": "start_shade", "rect": rect }),
        Piece::Fade(ms) => json!({ "kind": "fade", "rect": nothing, "ms": ms }),
        Piece::LoadingBar {
            rect,
            animate,
            timeline,
        } => {
            json!({ "kind": "loading_bar", "rect": rect, "animate": animate, "timeline": timeline })
        }
        Piece::BufferShade(rect) => json!({ "kind": "buffer_shade", "rect": rect }),
        Piece::SkipChip {
            rect,
            change,
            landing,
        } => json!({ "kind": "skip_chip", "rect": rect, "change": change, "landing": landing }),
        Piece::TransportShade(rect) => json!({ "kind": "transport_shade", "rect": rect }),
        Piece::Box {
            rect,
            radius,
            fill,
            border,
            border_width,
        } => json!({ "kind": "box", "rect": rect, "radius": radius, "fill": fill, "border": border,
            "border_width": border_width }),
        Piece::Text {
            rect,
            text,
            weight,
            size,
            line,
            color,
            lines,
            centered,
            right,
            system_font: None,
            spacing,
            fits_in_xaml: false,
        } => {
            json!({ "kind": "text", "rect": rect, "text": text, "weight": weight, "size": size, "line": line,
            "color": color, "lines": lines, "centered": centered, "right": right, "spacing": spacing })
        }
        Piece::Clip(rect) => json!({ "kind": "clip", "rect": rect }),
        Piece::Fill(fill) => json!({ "kind": "fill", "rect": fill.rect, "radius": fill.radius,
            "color": fill.color, "grow": fill.grow, "from": fill.from, "to": fill.to, "ms": fill.ms }),
        Piece::Picture {
            rect,
            radius,
            path,
            blur,
            logo,
        } => {
            let mut words =
                json!({ "kind": "picture", "rect": rect, "radius": radius, "path": path });
            if *logo {
                words["logo"] = json!(true);
            }
            if *blur > 0.0 {
                words["blur"] = json!(blur);
            }
            words
        }
        Piece::Text { .. } => panic!("no text of the player has a font of its own: {piece:?}"),
    }
}

/// Every number as an f32: that is what the drawing read of the old ones.
fn as_drawn(value: &Value) -> Value {
    match value {
        Value::Number(number) => json!(number.as_f64().unwrap() as f32),
        Value::Array(values) => values.iter().map(as_drawn).collect(),
        Value::Object(fields) => {
            let field = |(name, value): (&String, &Value)| (name.clone(), as_drawn(value));
            Value::Object(fields.iter().map(field).collect::<Map<_, _>>())
        }
        value => value.clone(),
    }
}

fn same(name: &str, new: &Value) {
    let old = as_drawn(&OLD[name]);
    let new = as_drawn(new);
    assert_eq!(new, old, "{name}");
}

fn same_parts(name: &str, parts: &[Vec<Piece>]) {
    let parts: Vec<Vec<Value>> = parts
        .iter()
        .map(|part| part.iter().map(words).collect())
        .collect();
    same(name, &json!(parts));
}

#[test]
fn the_skip_pill() {
    let screen = &mut Screen::default();
    for (which, size) in SIZES {
        let look = SkipLook {
            kind: SkipPillKind::SkipIntro,
            fill: Some(FillRun {
                from: 0.123456,
                ms: (1.0 - 0.123456) * 10_000.0,
            }),
            is_focused: true,
            is_lifted: false,
            animates: true,
        };
        let mut is_same = |name: &str, look: SkipLook| {
            let pieces = pieces::skip_pill(&look, size, screen);
            same_parts(&format!("{name}{which}"), &[pieces]);
        };
        is_same("skip intro focused", look);
        let look = SkipLook {
            kind: SkipPillKind::WatchIntro,
            fill: Some(FillRun { from: 0.5, ms: 0.0 }),
            is_focused: false,
            is_lifted: true,
            animates: false,
        };
        is_same("watch intro lifted", look);
        let look = SkipLook {
            kind: SkipPillKind::SkipCredits,
            fill: None,
            is_focused: false,
            is_lifted: false,
            animates: true,
        };
        is_same("skip credits plain", look);
    }
}

#[test]
fn the_buffering_pill() {
    for (name, kind, from, ms, focus) in [
        (
            "prompt runs",
            PillKind::Prompt,
            0.8765,
            8765.0,
            Focus::Primary,
        ),
        ("prompt stands", PillKind::Prompt, 0.4321, 0.0, Focus::Keep),
        ("undo", PillKind::Undo, 1.0, 10_000.0, Focus::None),
    ] {
        let fill = FillRun { from, ms };
        let look = PillLook { kind, fill, focus };
        let pieces = pieces::quality_pill(&look, &mut Screen::default());
        same_parts(name, &[pieces]);
    }
}

#[test]
fn the_card() {
    let long = "S01E05–E06 · A name that is far too long to stand in one line of the card, and even in two of them";
    for (which, size) in SIZES {
        let is_same = |name: &str, look: CardLook| {
            let pieces = pieces::card(&look, size, &mut Screen::default());
            same_parts(&format!("{name}{which}"), &[pieces]);
        };
        let look = CardLook {
            title: "S01E05 · What follows".into(),
            still: Some(path("/still.jpg")),
            countdown: Some(7),
            focus: Focus::PlayNext,
        };
        is_same("card counts", look);
        let look = CardLook {
            title: long.into(),
            still: None,
            countdown: None,
            focus: Focus::Hide,
        };
        is_same("card asks", look);
    }
}

#[test]
fn the_feedback_of_a_skip() {
    let facts = Visit::plays(&film()).facts;
    let mut feedback = Feedback::default();
    feedback.show(30, 130.0, facts.now_ms);
    feedback.update(&facts, 100.0, false);
    let shown = feedback.shown.unwrap();
    for (which, size) in SIZES {
        let pieces = pieces::feedback(&shown, size, &region());
        same_parts(&format!("feedback{which}"), &[pieces]);
    }
}

#[test]
fn the_bar_of_a_wait() {
    for (which, size) in SIZES {
        for (name, is_on_timeline) in [("wait", false), ("wait on timeline", true)] {
            let look = WaitBar {
                is_on_timeline,
                animates: !is_on_timeline,
            };
            same_parts(&format!("{name}{which}"), &[pieces::wait_bar(look, size)]);
        }
    }
}

#[test]
fn the_start_screen() {
    let bare = StartLook {
        title: "Night Drive".into(),
        episode: "".into(),
        status: "Starting".into(),
        backdrop: None,
        logo: None,
        shows_title: false,
        fades: false,
        animates: true,
    };
    same_parts("start bare", &pieces::start_layers(&bare));
    let fades = StartLook {
        shows_title: true,
        fades: true,
        animates: false,
        ..bare.clone()
    };
    same_parts("start fades", &pieces::start_layers(&fades));
    let full = StartLook {
        title: "The Show".into(),
        episode: "S01E04 · Its own name".into(),
        status: "Resuming at 1:40".into(),
        backdrop: Some(path("/back.jpg")),
        logo: Some(path("/logo.png")),
        shows_title: true,
        ..bare
    };
    same_parts("start full", &pieces::start_layers(&full));
}

#[test]
fn the_pane_of_figures() {
    let screen = &mut Screen::default();
    let row = |name: &str, value: &str| (name.to_owned(), value.to_owned());
    let mut rows = vec![
        row("Short", "1"),
        row("Empty", ""),
        row("Long value", &"a value of many words ".repeat(12)),
        row(
            "A name that has no room in its column at all, however wide it is",
            "x",
        ),
    ];
    let mut pane = Pane::default();
    pane.put_up(true);
    pane.set(rows[..2].to_vec());
    same_parts("pane small", &[pane.pieces(screen)]);
    rows.extend((0..9).map(|i| (format!("Row {i}"), format!("{} ms", i * 7))));
    pane.set(rows);
    same_parts("pane", &[pane.pieces(screen)]);
    pane.scroll(60.0);
    same_parts("pane scrolled", &[pane.pieces(screen)]);
    pane.scroll(9999.0);
    same_parts("pane at its end", &[pane.pieces(screen)]);
}

fn control_words(content: &Controls) -> Value {
    let button = |button: &Button| {
        let mut words = json!({ "glyph": button.glyph, "name": button.name });
        if button.right {
            words["label"] = json!(button.label);
            words["value"] = json!(button.value);
            words["right"] = json!(true);
        }
        words
    };
    let buttons: Vec<Value> = content.buttons.iter().map(button).collect();
    json!({ "eyebrow": content.eyebrow, "title": content.title, "buttons": buttons, "chapters": content.chapters })
}

#[test]
fn the_controls() {
    let mut visit = Visit::plays(&film());
    visit.tap(ENTER);
    same(
        "controls film",
        &control_words(visit.screen.content.as_ref().unwrap()),
    );
    let mut visit = Visit::plays(&episode());
    visit.at(100.0);
    super::up_next::answer_next(&mut visit, Some(super::up_next::next_episode(1, json!({}))));
    visit.tap(ENTER);
    same(
        "controls episode",
        &control_words(visit.screen.content.as_ref().unwrap()),
    );
}

fn shelf_words(shelf: &Shelf) -> Value {
    let mut words = json!({ "opener": shelf.opener, "tabs": shelf.tabs, "tab": shelf.tab, "on_tab": shelf.on_tab });
    if let Some(item) = shelf.item {
        words["item"] = json!(item);
    }
    let (name, content) = match &shelf.content {
        Content::Info(Info {
            eyebrow,
            title,
            facts,
            ends,
        }) => (
            "info",
            json!({ "eyebrow": eyebrow, "title": title, "facts": facts, "ends": ends }),
        ),
        Content::Stats(Stats {
            rows,
            page,
            pages,
            label,
        }) => (
            "stats",
            json!({ "rows": rows, "page": page, "pages": pages, "label": label }),
        ),
        Content::Pills(Pills { items, hint }) => {
            let pill = |pill: &Pill| json!({ "label": pill.label, "selected": pill.selected, "enabled": pill.enabled });
            let mut words = json!({ "items": items.iter().map(pill).collect::<Vec<_>>() });
            if !hint.is_empty() {
                words["hint"] = json!(hint);
            }
            ("pills", words)
        }
        Content::Chapters(tiles) => {
            let tile = |tile: &Tile| json!({ "caption": tile.caption, "key": tile.key });
            ("chapters", tiles.iter().map(tile).collect())
        }
        Content::Empty => return words,
    };
    words[name] = content;
    words
}

#[test]
fn the_shelf() {
    let mut film = film();
    film["versions"][0]["subtitle_tracks"][1]["codec"] = json!(" ");
    let mut visit = Visit::plays(&film);
    visit.wait(100);
    visit.tap(PAD_MENU);
    let mut is_same = |name: &str, keys: &[i32]| {
        for key in keys {
            visit.tap(*key);
        }
        let mut words = shelf_words(visit.screen.shelf.as_ref().unwrap());
        // The facts and figures are bale-core's own, and tested there.
        let old = &OLD[name];
        for (part, field) in [
            ("info", "facts"),
            ("stats", "rows"),
            ("stats", "pages"),
            ("stats", "label"),
        ] {
            if let Some(value) = old.get(part).and_then(|part| part.get(field)) {
                words[part][field] = value.clone();
            }
        }
        same(name, &words);
    };
    is_same("shelf info", &[]);
    is_same("shelf stats", &[RIGHT, DOWN, RIGHT]);
    is_same("shelf video", &[UP, RIGHT, DOWN]);
    is_same("shelf audio", &[UP, RIGHT, DOWN, RIGHT]);
    is_same("shelf subtitles", &[UP, RIGHT, DOWN]);
    is_same("shelf chapters", &[UP, RIGHT, DOWN, RIGHT, RIGHT]);
}

fn path(path: &str) -> Arc<Path> {
    Path::new(path).into()
}
