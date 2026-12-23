//! A page as a Trueline screen (Trueline's README, "A screen"): the parts laid out on screen, in epx from the
//! screen's top left, with the relations the spec's geometry rules ask of them (edges, gaps, sizes, cut-offs,
//! centring). `win` gathers where things are; this module names them and writes the JSON, so its shape is tested on
//! Linux.

use crate::layout::Layout;

/// A box in epx: left, top, width, height.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    /// A box in pixels (left, top, width, height) as epx, moved by `(dx, dy)` epx.
    pub fn from_px(px: [f32; 4], scale: f32, (dx, dy): (f32, f32)) -> Self {
        Self::new(
            px[0] / scale + dx,
            px[1] / scale + dy,
            px[2] / scale,
            px[3] / scale,
        )
    }

    pub fn right(&self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }

    /// The smallest box holding both.
    pub fn union(&self, other: &Rect) -> Rect {
        let (x, y) = (self.x.min(other.x), self.y.min(other.y));
        Rect::new(
            x,
            y,
            self.right().max(other.right()) - x,
            self.bottom().max(other.bottom()) - y,
        )
    }

    /// Whether some of it (more than a hair) is inside `left..right` across and `top..bottom` down.
    pub fn meets(&self, (left, top, right, bottom): (f32, f32, f32, f32)) -> bool {
        const HAIR: f32 = 0.5;
        self.right() > left + HAIR
            && self.x < right - HAIR
            && self.bottom() > top + HAIR
            && self.y < bottom - HAIR
    }
}

/// A property's value.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Text(String),
    Number(f32),
    Flag(bool),
    /// A region, `[x, y, w, h]`.
    Region(Rect),
}

impl From<Rect> for Value {
    fn from(rect: Rect) -> Self {
        Value::Region(rect)
    }
}

impl From<&str> for Value {
    fn from(text: &str) -> Self {
        Value::Text(text.to_owned())
    }
}

impl From<String> for Value {
    fn from(text: String) -> Self {
        Value::Text(text)
    }
}

impl From<f32> for Value {
    fn from(number: f32) -> Self {
        Value::Number(number)
    }
}

impl From<bool> for Value {
    fn from(flag: bool) -> Self {
        Value::Flag(flag)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub id: String,
    pub kind: &'static str,
    pub name: String,
    pub rect: Rect,
    /// Relations and extras (`in`, `edge`, `alike`, ...), in the order they were added.
    pub more: Vec<(&'static str, Value)>,
}

impl Item {
    pub fn new(
        id: impl Into<String>,
        kind: &'static str,
        name: impl Into<String>,
        rect: Rect,
    ) -> Self {
        Self {
            id: id.into(),
            kind,
            name: name.into(),
            rect,
            more: Vec::new(),
        }
    }

    pub fn with(mut self, key: &'static str, value: impl Into<Value>) -> Self {
        self.more.push((key, value.into()));
        self
    }

    /// `bleed: true` when `bleed`: it may go past the safe area.
    pub fn bleed(self, bleed: bool) -> Self {
        if bleed {
            self.with("bleed", true)
        } else {
            self
        }
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        self.more.iter().find(|(k, _)| *k == key).map(|(_, v)| v)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    pub name: String,
    pub width: f32,
    pub height: f32,
    /// Where content starts on the left (and ends on the right).
    pub margin: f32,
    /// The title-safe area: left, top, right, bottom.
    pub safe: [f32; 4],
    /// Part of the next card in a row may show at the right edge.
    pub peek: bool,
    pub items: Vec<Item>,
}

impl Screen {
    /// A screen of `width` × `height` epx with the margin and safe area of `layout`'s tokens.
    pub fn new(
        name: impl Into<String>,
        layout: &Layout,
        (width, height): (f32, f32),
        peek: bool,
    ) -> Self {
        Self {
            name: name.into(),
            width,
            height,
            margin: layout.content_left,
            safe: [
                layout.safe_left,
                layout.platform.safe_top,
                layout.safe_right,
                layout.safe_bottom,
            ],
            peek,
            items: Vec::new(),
        }
    }

    pub fn push(&mut self, item: Item) {
        if item.rect.w > 0.0 && item.rect.h > 0.0 {
            self.items.push(item);
        }
    }

    pub fn to_json(&self) -> String {
        let mut out = String::from("{\"version\":1,\"name\":");
        string(&mut out, &self.name);
        out.push_str(",\"screen\":{\"width\":");
        number(&mut out, self.width);
        out.push_str(",\"height\":");
        number(&mut out, self.height);
        out.push_str(",\"margin\":");
        number(&mut out, self.margin);
        out.push_str(",\"safe\":[");
        for (i, side) in self.safe.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            number(&mut out, *side);
        }
        out.push_str("],\"peek\":");
        out.push_str(if self.peek { "true" } else { "false" });
        out.push_str("},\"items\":[");
        for (i, item) in self.items.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push_str("{\"id\":");
            string(&mut out, &item.id);
            out.push_str(",\"kind\":");
            string(&mut out, item.kind);
            out.push_str(",\"name\":");
            string(&mut out, &item.name);
            for (key, value) in [
                ("x", item.rect.x),
                ("y", item.rect.y),
                ("w", item.rect.w),
                ("h", item.rect.h),
            ] {
                out.push_str(",\"");
                out.push_str(key);
                out.push_str("\":");
                number(&mut out, value);
            }
            for (key, value) in &item.more {
                out.push(',');
                string(&mut out, key);
                out.push(':');
                match value {
                    Value::Text(text) => string(&mut out, text),
                    Value::Number(n) => number(&mut out, *n),
                    Value::Flag(flag) => out.push_str(if *flag { "true" } else { "false" }),
                    Value::Region(r) => {
                        out.push('[');
                        for (k, n) in [r.x, r.y, r.w, r.h].into_iter().enumerate() {
                            if k > 0 {
                                out.push(',');
                            }
                            number(&mut out, n);
                        }
                        out.push(']');
                    }
                }
            }
            out.push('}');
        }
        out.push_str("]}");
        out
    }
}

/// Where a card's parts are, in epx on screen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CardParts {
    pub art: Rect,
    pub corner: f32,
    pub caption: Option<Rect>,
    pub progress: Option<Rect>,
    /// Each badge's box and its label.
    pub badges: Vec<(Rect, Rect)>,
    /// The focus ring around the art, when the card has focus.
    pub ring: Option<Rect>,
    /// The watch-status corner (a count's circle or pill, or the check's circle), its mark, and whether the mark is
    /// text.
    pub status: Option<(Rect, Rect, bool)>,
    /// The play sign: its circle in the middle of the art, and its triangle.
    pub play: Option<(Rect, Rect)>,
    /// The card may go past the safe area (a row the grid's bottom fade runs over).
    pub bleed: bool,
}

/// A card's items: the art (`card` in `row`, sizes `alike` along the row, `corner` its radius), its caption (flush
/// left with the art), its progress bar (centred across, as far from the bottom as from the sides), badges and ring.
pub fn push_card(screen: &mut Screen, id: &str, row: &str, card: &CardParts) {
    screen.push(
        Item::new(id, "card", "card", card.art)
            .with("in", row)
            .with("alike", format!("cards of {row}"))
            .with("corner", card.corner)
            .bleed(card.bleed),
    );
    if let Some(caption) = card.caption {
        screen.push(
            Item::new(format!("{id}-caption"), "caption", "caption", caption)
                .with("in", id)
                .with("flush", "left")
                .bleed(card.bleed),
        );
    }
    if let Some(bar) = card.progress {
        screen.push(
            Item::new(format!("{id}-progress"), "mark", "progress bar", bar)
                .with("in", id)
                .with("centre", "x")
                .with("inset", "bottom"),
        );
    }
    for (k, (badge, label)) in card.badges.iter().enumerate() {
        let badge_id = format!("{id}-badge{k}");
        screen.push(Item::new(&badge_id, "badge", "badge", *badge).with("in", id));
        screen.push(
            Item::new(format!("{badge_id}-label"), "text", "badge label", *label)
                .with("in", badge_id.as_str())
                .with("centre", "y")
                .with("ink", true),
        );
    }
    if let Some((corner, mark, text)) = card.status {
        let corner_id = format!("{id}-status");
        screen.push(Item::new(&corner_id, "badge", "watch status", corner).with("in", id));
        let (kind, name) = if text {
            ("text", "episodes left")
        } else {
            ("icon", "watched check")
        };
        screen.push(
            Item::new(format!("{corner_id}-mark"), kind, name, mark)
                .with("in", corner_id.as_str())
                .with("centre", "xy")
                .with("ink", true),
        );
    }
    if let Some((circle, triangle)) = card.play {
        let sign_id = format!("{id}-play");
        screen.push(
            Item::new(&sign_id, "badge", "play sign", circle)
                .with("in", id)
                .with("centre", "xy"),
        );
        screen.push(
            Item::new(format!("{sign_id}-mark"), "icon", "play triangle", triangle)
                .with("in", sign_id.as_str())
                .with("centre", "xy"),
        );
    }
    if let Some(ring) = card.ring {
        screen.push(Item::new(format!("{id}-ring"), "ring", "focus ring", ring));
    }
}

fn number(out: &mut String, value: f32) {
    use std::fmt::Write;
    let value = if value.is_finite() { value } else { 0.0 };
    // Thousandths are finer than any pixel; whole numbers stay whole.
    let rounded = (f64::from(value) * 1000.0).round() / 1000.0;
    let _ = write!(out, "{}", if rounded == 0.0 { 0.0 } else { rounded });
}

fn string(out: &mut String, text: &str) {
    use std::fmt::Write;
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// A mixed-case label's first capital and first plain small letter (char indices), the regions Trueline centres a
/// label by (its `capital` and `low`, as exporters/bale-render does): halfway between them is the spec's optical
/// centre (ui-pages.md B.1). None when the label lacks either.
pub fn capital_and_low(text: &str) -> Option<(usize, usize)> {
    let capital = text.chars().position(|c| c.is_ascii_uppercase())?;
    let low = text.chars().position(|c| "acemnorsuvwxz".contains(c))?;
    Some((capital, low))
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_label_is_centred_by_its_first_capital_and_first_plain_small_letter() {
        use super::capital_and_low;
        // "Play": P, then the a (l and y have ascender and tail, so they don't count).
        assert_eq!(capital_and_low("Play"), Some((0, 2)));
        assert_eq!(capital_and_low("Start Over"), Some((0, 2)));
        assert_eq!(capital_and_low("Resume"), Some((0, 1)));
        assert_eq!(capital_and_low("play"), None);
        assert_eq!(capital_and_low("HD"), None);
    }

    #[test]
    fn a_region_is_written_as_an_array() {
        use super::{Item, Rect};
        let item = Item::new("l", "text", "label", Rect::new(0.0, 0.0, 4.0, 2.0))
            .with("capital", Rect::new(1.0, 2.5, 3.0, 4.0));
        let mut screen = super::Screen::new(
            "s",
            &crate::layout::Layout::new(crate::layout::XBOX),
            (1920.0, 1080.0),
            true,
        );
        screen.push(item);
        assert!(
            screen.to_json().contains("\"capital\":[1,2.5,3,4]"),
            "{}",
            screen.to_json()
        );
    }

    use super::*;
    use crate::layout::XBOX;

    fn screen() -> Screen {
        let layout = Layout::new(XBOX);
        Screen::new("Landing \"test\"", &layout, (960.0, 540.0), true)
    }

    #[test]
    fn the_screen_takes_its_margin_and_safe_area_from_the_tokens() {
        let layout = Layout::new(XBOX);
        let s = screen();
        assert_eq!(s.margin, layout.content_left);
        assert_eq!(
            s.safe,
            [
                layout.safe_left,
                XBOX.safe_top,
                layout.safe_right,
                layout.safe_bottom
            ]
        );
        let json = s.to_json();
        assert!(json.starts_with("{\"version\":1,\"name\":\"Landing \\\"test\\\"\",\"screen\":{\"width\":960,\"height\":540,"));
        assert!(json.contains("\"peek\":true},\"items\":[]}"), "{json}");
    }

    #[test]
    fn a_card_brings_its_parts_and_their_relations() {
        let mut s = screen();
        s.push(Item::new(
            "row0",
            "row",
            "row 1",
            Rect::new(0.0, 300.0, 960.0, 150.0),
        ));
        let card = CardParts {
            art: Rect::new(54.0, 330.0, 100.0, 150.0),
            corner: 6.0,
            caption: Some(Rect::new(54.0, 484.0, 100.0, 12.0)),
            progress: Some(Rect::new(62.0, 469.0, 84.0, 3.0)),
            badges: vec![(
                Rect::new(58.0, 334.0, 20.0, 8.0),
                Rect::new(60.0, 335.0, 16.0, 6.0),
            )],
            ring: Some(Rect::new(50.0, 326.0, 108.0, 158.0)),
            status: Some((
                Rect::new(120.0, 334.0, 30.0, 16.0),
                Rect::new(128.0, 336.0, 14.0, 12.0),
                true,
            )),
            play: Some((
                Rect::new(89.0, 390.0, 30.0, 30.0),
                Rect::new(97.0, 398.0, 14.0, 14.0),
            )),
            bleed: false,
        };
        push_card(&mut s, "row0-card0", "row0", &card);
        let json = s.to_json();
        for part in [
            "{\"id\":\"row0-card0\",\"kind\":\"card\",\"name\":\"card\",\"x\":54,\"y\":330,\"w\":100,\"h\":150,\"in\":\"row0\",\"alike\":\"cards of row0\",\"corner\":6}",
            "{\"id\":\"row0-card0-caption\",\"kind\":\"caption\",\"name\":\"caption\",\"x\":54,\"y\":484,\"w\":100,\"h\":12,\"in\":\"row0-card0\",\"flush\":\"left\"}",
            "\"id\":\"row0-card0-progress\",\"kind\":\"mark\",\"name\":\"progress bar\",\"x\":62,\"y\":469,\"w\":84,\"h\":3,\"in\":\"row0-card0\",\"centre\":\"x\",\"inset\":\"bottom\"}",
            "\"id\":\"row0-card0-badge0\",\"kind\":\"badge\"",
            "\"id\":\"row0-card0-badge0-label\",\"kind\":\"text\",\"name\":\"badge label\",\"x\":60,\"y\":335,\"w\":16,\"h\":6,\"in\":\"row0-card0-badge0\",\"centre\":\"y\",\"ink\":true}",
            "\"id\":\"row0-card0-ring\",\"kind\":\"ring\"",
            "{\"id\":\"row0-card0-play\",\"kind\":\"badge\",\"name\":\"play sign\",\"x\":89,\"y\":390,\"w\":30,\"h\":30,\"in\":\"row0-card0\",\"centre\":\"xy\"}",
            "{\"id\":\"row0-card0-play-mark\",\"kind\":\"icon\",\"name\":\"play triangle\",\"x\":97,\"y\":398,\"w\":14,\"h\":14,\"in\":\"row0-card0-play\",\"centre\":\"xy\"}",
            "{\"id\":\"row0-card0-status\",\"kind\":\"badge\",\"name\":\"watch status\",\"x\":120,\"y\":334,\"w\":30,\"h\":16,\"in\":\"row0-card0\"}",
            "{\"id\":\"row0-card0-status-mark\",\"kind\":\"text\",\"name\":\"episodes left\",\"x\":128,\"y\":336,\"w\":14,\"h\":12,\"in\":\"row0-card0-status\",\"centre\":\"xy\",\"ink\":true}",
        ] {
            assert!(json.contains(part), "{part} missing from {json}");
        }
    }

    #[test]
    fn nothing_empty_is_listed_and_numbers_stay_short() {
        let mut s = screen();
        s.push(Item::new(
            "none",
            "text",
            "nothing",
            Rect::new(1.0, 1.0, 0.0, 5.0),
        ));
        s.push(Item::new(
            "t",
            "text",
            "line\n2",
            Rect::new(1.0 / 3.0, f32::NAN, 2.0, -0.0001),
        ));
        s.push(Item::new("u", "text", "u", Rect::new(1.0 / 3.0, 2.5, 2.0, 1.0)).with("ink", true));
        let json = s.to_json();
        assert!(!json.contains("\"none\""));
        assert!(!json.contains("\"t\""));
        assert!(
            json.contains("\"x\":0.333,\"y\":2.5,\"w\":2,\"h\":1,\"ink\":true"),
            "{json}"
        );
    }

    #[test]
    fn a_box_meets_a_region_only_by_more_than_a_hair() {
        let r = Rect::new(10.0, 10.0, 10.0, 10.0);
        assert!(r.meets((0.0, 0.0, 15.0, 15.0)));
        assert!(!r.meets((0.0, 0.0, 10.2, 100.0)));
        assert!(!r.meets((0.0, 19.8, 100.0, 100.0)));
        assert_eq!(
            r.union(&Rect::new(30.0, 0.0, 5.0, 5.0)),
            Rect::new(10.0, 0.0, 25.0, 20.0)
        );
        assert_eq!(
            Rect::from_px([8.0, 4.0, 20.0, 10.0], 2.0, (1.0, 2.0)),
            Rect::new(5.0, 4.0, 10.0, 5.0)
        );
    }

    /// Writes a sample screen for `uv run trueline` when `TRUELINE_SAMPLE` names a file.
    #[test]
    fn a_sample_screen_for_trueline() {
        let Ok(path) = std::env::var("TRUELINE_SAMPLE") else {
            return;
        };
        let layout = Layout::new(XBOX);
        let mut s = Screen::new("sample", &layout, (XBOX.width, XBOX.height), true);
        let slots = layout.poster;
        let top = layout.first_row_line;
        let row_h = layout.row_height(&slots);
        s.push(Item::new(
            "row0",
            "row",
            "row 1",
            Rect::new(0.0, top, XBOX.width, row_h),
        ));
        s.push(
            Item::new(
                "row0-heading",
                "heading",
                "heading of row 1",
                Rect::new(layout.content_left, top, 120.0, layout.heading.line),
            )
            .with("in", "row0")
            .with("edge", "left"),
        );
        let art_y = top + layout.heading_to_art;
        for k in 0..slots.count + 1 {
            let x = slots.left + k as f32 * slots.pitch;
            let inset = layout.gap_m;
            let bar = layout.progress_height;
            push_card(
                &mut s,
                &format!("row0-card{k}"),
                "row0",
                &CardParts {
                    art: Rect::new(x, art_y, slots.width, slots.height),
                    corner: slots.radius,
                    caption: Some(Rect::new(
                        x,
                        art_y + slots.height + layout.gap_s,
                        slots.width,
                        layout.body.line,
                    )),
                    progress: (k == 0).then(|| {
                        Rect::new(
                            x + inset,
                            crate::layout::progress_bar_top(slots.height, inset, bar) + art_y,
                            slots.width - 2.0 * inset,
                            bar,
                        )
                    }),
                    badges: Vec::new(),
                    ring: (k == 0).then(|| {
                        let r = layout.focus_reach;
                        Rect::new(
                            x - r,
                            art_y - r,
                            slots.width + 2.0 * r,
                            slots.height + 2.0 * r,
                        )
                    }),
                    status: None,
                    play: None,
                    bleed: false,
                },
            );
        }
        std::fs::write(path, s.to_json()).unwrap();
    }
}
