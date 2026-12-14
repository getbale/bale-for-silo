//! Choose a picture (ui-pages.md B.2 item 10; ProfilePicturePage), drawn for a host that keeps every decision: the
//! title, a row of style pills with Shuffle at its end, six by three round pictures with a check on the current one,
//! and the big picture with the profile's name beside them. The host sends the page and its places (epx) as JSON;
//! pictures come as files by key. Events: a pill or picture chosen, the pictures wanted, focus.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use windows::UI::Composition::{Compositor, ContainerVisual};
use windows_core::Result;
use windows_numerics::Vector2;

use super::gfx::{Drawn, Graphics, point};
use super::round::{self, Pictures};
use super::system::{GpuMemory, Memory, UiThread};
use super::text::{Font, Text};
use crate::avatars::{At, COLUMNS, Chooser, Move};
use crate::icon::Icon;
use crate::input::Action;
use crate::layout::{Layout, XBOX, color, scale_for};
use crate::log;
use crate::trueline::{Item as Part, Rect, Screen};

super::slot::page_slot!(AvatarsView);

/// LayoutColors: the pill fills, the quiet pill label, the empty picture's fill.
const PILL_REST: f32 = 0.10;
const PILL_SELECTED: f32 = 0.20;
const PILL_LABEL_REST: f32 = 0.60;
const EMPTY_FILL: f32 = 0.06;
/// ProfilesLayout.CheckStroke.
const CHECK_STROKE: f32 = 3.0;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pill {
    pub label: String,
    pub active: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Picture {
    pub key: String,
    pub current: bool,
    /// What Narrator says ("Picture 3, current").
    pub name: String,
}

/// The places as the host's layout has them, in epx.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Places {
    pub title: (f32, f32),
    /// The pill row's left, top and width (Shuffle ends on its right).
    pub pills: (f32, f32, f32),
    /// The grid's column lefts, top, row pitch and picture size.
    pub lefts: Vec<f32>,
    pub top: f32,
    pub pitch: f32,
    pub size: f32,
    /// The big picture's column: left, width, and its picture size; centred between the grid's top and `bottom`.
    pub preview: (f32, f32, f32),
    pub bottom: f32,
    pub check: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Content {
    pub title: String,
    pub pills: Vec<Pill>,
    /// Shuffle's label, when shown (not for Initials).
    pub shuffle: Option<String>,
    pub pictures: Vec<Picture>,
    /// The big picture until a picture has focus (the form's own), and the name under it.
    pub preview: Option<String>,
    pub name: String,
    /// No name typed: `name` is the placeholder, in the caption colour.
    pub placeholder: bool,
    /// The accent mark's fill and the check's ink on it.
    pub mark: u32,
    pub mark_ink: u32,
    pub places: Places,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Chosen(At),
    Want(String),
    Focus(At, String),
}

/// The keys as a JSON array of strings.
fn json_keys(keys: &[String]) -> String {
    let mut out = String::from("[");
    for (k, key) in keys.iter().enumerate() {
        if k > 0 {
            out.push(',');
        }
        out.push('"');
        for c in key.chars() {
            match c {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
                c => out.push(c),
            }
        }
        out.push('"');
    }
    out.push(']');
    out
}

type Mark = (String, &'static str, String, [f32; 4]);

struct Strip {
    track: ContainerVisual,
    viewport: f32,
    total: f32,
    // Left, width and Trueline mark for each style.
    pills: Vec<(f32, f32, usize)>,
    left: f32,
}

pub struct AvatarsView {
    gfx: Graphics,
    ui: UiThread,
    events: Arc<dyn Fn(Event) + Send + Sync>,
    root: ContainerVisual,
    window: (f32, f32),
    content: Content,
    model: Chooser,
    active: bool,
    rebuilding: bool,
    files: HashMap<String, Option<PathBuf>>,
    asked: HashSet<String>,
    pictures: Pictures,
    layers: Vec<(At, bool, ContainerVisual)>,
    /// The picture last focused, shown big (ProfilePicturePage: the slot's GotFocus).
    previewed: Option<String>,
    /// How far the pills are scrolled, in epx.
    scroll: f32,
    strip: Option<Strip>,
    previews: HashMap<String, ContainerVisual>,
    _drawn: Vec<Drawn>,
    marks: Vec<Mark>,
}

impl AvatarsView {
    pub fn new(
        compositor: &Compositor,
        root: &ContainerVisual,
        window: (f32, f32),
        fonts: &std::path::Path,
        ui: UiThread,
        events: Arc<dyn Fn(Event) + Send + Sync>,
    ) -> Result<Self> {
        Ok(Self {
            gfx: Graphics::new(compositor, fonts)?,
            ui,
            events,
            root: root.clone(),
            window,
            content: Content::default(),
            model: Chooser::default(),
            active: true,
            rebuilding: false,
            files: HashMap::new(),
            asked: HashSet::new(),
            pictures: Pictures::default(),
            layers: Vec::new(),
            previewed: None,
            scroll: 0.0,
            strip: None,
            previews: HashMap::new(),
            _drawn: Vec::new(),
            marks: Vec::new(),
        })
    }

    fn send(&self, event: Event) {
        let events = self.events.clone();
        self.ui.post(move || events(event));
    }

    fn pill_count(&self) -> usize {
        self.content.pills.len() + usize::from(self.content.shuffle.is_some())
    }

    pub fn set(&mut self, content: Content) -> Result<()> {
        if content == self.content {
            return Ok(());
        }
        self.content = content;
        let active = self
            .content
            .pills
            .iter()
            .position(|p| p.active)
            .unwrap_or(0);
        self.model
            .set(self.pill_count(), self.content.pictures.len(), active);
        let wanted: Vec<String> = self
            .content
            .pictures
            .iter()
            .map(|p| Some(p.key.clone()))
            .chain([self.content.preview.clone()])
            .flatten()
            .filter(|key| !self.files.contains_key(key) && self.asked.insert(key.clone()))
            .collect();
        if !wanted.is_empty() {
            self.send(Event::Want(json_keys(&wanted)));
        }
        self.draw()?;
        self.tell();
        Ok(())
    }

    pub fn picture(&mut self, key: &str, path: Option<PathBuf>) -> Result<()> {
        self.asked.remove(key);
        self.pictures.delivered(&self.gfx, key, path.as_deref())?;
        self.files.insert(key.to_owned(), path);
        Ok(())
    }

    /// Focus on `at`; `remember` is the picture Down from the pills lands on.
    pub fn focus(&mut self, at: At, remember: Option<usize>) -> Result<()> {
        if let Some(i) = remember {
            self.model.remember_picture(i);
        }
        if self.model.focus(at) {
            self.moved();
            self.show_focus()?;
            self.tell();
        }
        Ok(())
    }

    fn moved(&mut self) {
        if let At::Picture(i) = self.model.at()
            && let Some(p) = self.content.pictures.get(i)
        {
            self.previewed = Some(p.key.clone());
        }
    }

    pub fn input(&mut self, action: Action) -> Result<Move> {
        let moved = self.model.apply(action);
        match moved {
            Move::Moved => {
                self.moved();
                self.show_focus()?;
                self.tell();
            }
            Move::Chosen(at) => self.send(Event::Chosen(at)),
            _ => {}
        }
        Ok(moved)
    }

    fn name_of(&self, at: At) -> String {
        match at {
            At::Pill(i) => self
                .content
                .pills
                .get(i)
                .map(|p| p.label.clone())
                .or_else(|| self.content.shuffle.clone())
                .unwrap_or_default(),
            At::Picture(i) => self
                .content
                .pictures
                .get(i)
                .map(|p| p.name.clone())
                .unwrap_or_default(),
        }
    }

    fn tell(&self) {
        let at = self.model.at();
        self.send(Event::Focus(at, self.name_of(at)));
    }

    pub fn at(&self) -> At {
        self.model.at()
    }

    /// What focus is on, by name.
    pub fn focus_name(&self) -> String {
        self.name_of(self.model.at())
    }

    pub fn set_active(&mut self, active: bool) -> Result<()> {
        if active != self.active {
            self.active = active;
            self.show_focus()?;
        }
        Ok(())
    }

    pub fn resize(&mut self, window: (f32, f32)) -> Result<()> {
        if window != self.window {
            self.window = window;
            self.draw()?;
        }
        Ok(())
    }

    pub fn set_accent(&mut self, argb: u32) -> Result<()> {
        let _ = self.gfx.accent.set(argb);
        Ok(())
    }

    pub fn check_device(&mut self) {
        self.recover();
    }

    fn recover(&mut self) {
        if !self.rebuilding && self.gfx.is_lost() {
            log::write("graphics device lost: rebuilding the picture page");
            self.rebuilding = true;
            self.ui.post_idle(|| {
                with("rebuild", AvatarsView::rebuild);
            });
        }
    }

    pub fn trim(&self) {
        self.gfx.trim();
    }

    /// Inter as DirectWrite loaded it (Graphics::text_probe).
    pub fn text_probe(&self) -> Result<(String, u32, f32, f32)> {
        self.gfx.text_probe()
    }

    pub fn memory(&self) -> Memory {
        self.gfx.memory()
    }

    pub fn gpu_memory(&self) -> Result<GpuMemory> {
        self.gfx.gpu_memory()
    }

    pub fn rebuild(&mut self) -> Result<()> {
        self.rebuilding = false;
        self.root.Children()?.RemoveAll()?;
        self.pictures = Pictures::default();
        self.gfx.recreate_device()?;
        self.draw()
    }

    fn show_focus(&mut self) -> Result<()> {
        let focus = self.active.then(|| self.model.at());
        round::show(&self.layers, focus)?;
        let preview = self.previewed.as_ref().or(self.content.preview.as_ref());
        for (key, layer) in &self.previews {
            let visible = Some(key) == preview;
            if layer.IsVisible()? != visible {
                layer.SetIsVisible(visible)?;
            }
        }
        if let Some(strip) = &self.strip {
            let scale = scale_for(self.window, &XBOX);
            let target = match focus {
                Some(At::Pill(i)) => strip.pills.get(i).map(|&(left, width, _)| (left, width)),
                _ => None,
            };
            let offset = crate::avatars::reveal(
                (self.scroll * scale).round(),
                strip.viewport,
                strip.total,
                target,
            );
            self.scroll = offset / scale;
            strip.track.SetOffset(point(-offset, 0.0))?;
            for &(left, _, mark) in &strip.pills {
                self.marks[mark].3[0] = strip.left + left - offset;
            }
        }
        Ok(())
    }

    fn round(&self, side: f32) -> Result<ContainerVisual> {
        let cell = self.gfx.compositor.CreateContainerVisual()?;
        let children = cell.Children()?;
        let empty = self
            .gfx
            .fill(color::with_alpha(color::PRIMARY, EMPTY_FILL), side, side)?;
        empty.SetClip(&self.gfx.rounded_clip(side, side, side / 2.0)?)?;
        children.InsertAtTop(&empty)?;
        Ok(cell)
    }

    fn draw(&mut self) -> Result<()> {
        self.root.Children()?.RemoveAll()?;
        self.pictures.begin();
        self.layers.clear();
        self.marks.clear();
        let layout = Layout::new(XBOX);
        let scale = scale_for(self.window, &XBOX);
        let px = |epx: f32| (epx * scale).round();
        let u = layout.platform.height / 270.0;
        let root = self.root.Children()?;
        let mut drawn = Vec::new();
        let places = self.content.places.clone();
        let reach = px(layout.focus_reach);

        let text = |gfx: &Graphics,
                    text: &str,
                    font: Font,
                    style: crate::layout::TextSize,
                    line: f32,
                    ink: u32,
                    max: f32| {
            gfx.text(&Text {
                text,
                font,
                size: style.size * scale,
                line,
                color: ink,
                max_width: max.max(1.0),
                max_lines: 1,
                spacing: 0.0,
            })
        };

        // The title.
        let title = text(
            &self.gfx,
            &self.content.title,
            Font::Bold,
            layout.page_title,
            px(layout.page_title.line),
            color::PRIMARY,
            px(layout.content_right - layout.content_left),
        )?;
        title.place(px(places.title.0), px(places.title.1))?;
        root.InsertAtTop(&title.visual)?;
        self.marks
            .push(("title".into(), "text", "page title".into(), title.rect()?));
        drawn.push(title);

        // The pills (B.4 selector pills, the XAML LayoutV2Pill): white 10 %, 20 % when active, the label bright when
        // active or focused; the cursor line inside on focus. Shuffle on the row's right end; the styles scroll in the
        // rest so the focused one is in view.
        let height = px((14.0 * u / layout.platform.step + 0.001).floor() * layout.platform.step);
        let radius = (height / 2.0).round();
        let pad = px(layout.gap_m);
        let gap = px(layout.gap_s);
        let row_x = px(places.pills.0);
        let row_y = px(places.pills.1);
        let row_w = px(places.pills.2);
        let mut state = |label: &str,
                         active: bool,
                         focused: bool,
                         icon: bool|
         -> Result<(ContainerVisual, f32)> {
            let bright = active || focused;
            let ink = if bright {
                color::PRIMARY
            } else {
                color::with_alpha(color::PRIMARY, PILL_LABEL_REST)
            };
            let visual = self.gfx.compositor.CreateContainerVisual()?;
            let mut x = pad;
            let mut parts = Vec::new();
            if icon {
                // ProfilesLayout.ShuffleIconSize and ShuffleGap.
                let side = px(6.0 * u);
                let glyph = self.gfx.icon(Icon::RefreshCw, side, ink)?;
                glyph.place(x, ((height - side) / 2.0).round())?;
                x += side + px(3.0 * u);
                parts.push(glyph);
            }
            let label = text(
                &self.gfx,
                label,
                Font::Regular,
                layout.body,
                height,
                ink,
                row_w,
            )?;
            label.place(x, 0.0)?;
            x += label.visual.Size()?.X - 2.0 * label.inset as f32;
            parts.push(label);
            let width = x + pad;
            visual.SetSize(Vector2 {
                X: width,
                Y: height,
            })?;
            let children = visual.Children()?;
            let fill = self.gfx.fill(
                color::with_alpha(
                    color::PRIMARY,
                    if active { PILL_SELECTED } else { PILL_REST },
                ),
                width,
                height,
            )?;
            fill.SetClip(&self.gfx.rounded_clip(width, height, radius)?)?;
            children.InsertAtTop(&fill)?;
            for part in &parts {
                children.InsertAtTop(&part.visual)?;
            }
            if focused {
                children.InsertAtTop(&self.gfx.outline_in(
                    color::PRIMARY,
                    width,
                    height,
                    radius,
                    px(layout.focus_line),
                )?)?;
            }
            drawn.extend(parts);
            Ok((visual, width))
        };
        let mut pill = |label: &str,
                        active: bool,
                        index: usize,
                        icon: bool|
         -> Result<(ContainerVisual, f32)> {
            let group = self.gfx.compositor.CreateContainerVisual()?;
            let (rest, width) = state(label, active, false, icon)?;
            let (selected, _) = state(label, active, true, icon)?;
            for (on, layer) in [(false, rest), (true, selected)] {
                group.Children()?.InsertAtTop(&layer)?;
                self.layers.push((At::Pill(index), on, layer));
            }
            Ok((group, width))
        };
        let styles = self.content.pills.len();
        let mut right = row_x + row_w;
        if let Some(label) = self.content.shuffle.clone() {
            let (visual, w) = pill(&label, false, styles, true)?;
            right -= w;
            visual.SetOffset(point(right, row_y))?;
            root.InsertAtTop(&visual)?;
            self.marks.push((
                format!("pill{styles}"),
                "button",
                label,
                [right, row_y, w, height],
            ));
            right -= gap;
        }
        let mut built = Vec::new();
        for (i, p) in self.content.pills.clone().iter().enumerate() {
            let (visual, w) = pill(&p.label, p.active, i, false)?;
            built.push((visual, w, p.label.clone()));
        }
        let viewport = (right - row_x).max(1.0);
        let lefts: Vec<f32> = built
            .iter()
            .scan(0.0, |x, (_, w, _)| {
                let left = *x;
                *x += w + gap;
                Some(left)
            })
            .collect();
        let total = lefts.last().zip(built.last()).map_or(0.0, |(l, b)| l + b.1);
        let track = self.gfx.compositor.CreateContainerVisual()?;
        let mut pills = Vec::new();
        let strip = self.gfx.compositor.CreateContainerVisual()?;
        strip.SetOffset(point(row_x, row_y - reach))?;
        strip.SetSize(Vector2 {
            X: viewport + reach,
            Y: height + 2.0 * reach,
        })?;
        strip.SetClip(&self.gfx.compositor.CreateInsetClip()?)?;
        for (i, ((visual, w, label), left)) in built.into_iter().zip(lefts).enumerate() {
            visual.SetOffset(point(left, reach))?;
            track.Children()?.InsertAtTop(&visual)?;
            pills.push((left, w, self.marks.len()));
            self.marks.push((
                format!("pill{i}"),
                "button",
                label,
                [row_x + left, row_y, w, height],
            ));
        }
        strip.Children()?.InsertAtTop(&track)?;
        self.strip = Some(Strip {
            track,
            viewport,
            total,
            pills,
            left: row_x,
        });
        root.InsertAtTop(&strip)?;

        // The pictures: six by three, the check on the current one, the focus ring around.
        let side = px(places.size);
        for (k, picture) in self.content.pictures.iter().enumerate() {
            let Some(&left) = places.lefts.get(k % COLUMNS) else {
                break;
            };
            let x = px(left);
            let y = px(places.top + (k / COLUMNS) as f32 * places.pitch);
            let cell = self.round(side)?;
            self.pictures
                .add(&self.gfx, &cell, Some(&picture.key), side, None)?;
            cell.SetOffset(point(x, y))?;
            let children = cell.Children()?;
            {
                let ring = self.gfx.compositor.CreateContainerVisual()?;
                let outline = self.gfx.outline(
                    side + 2.0 * reach,
                    side + 2.0 * reach,
                    side / 2.0 + reach,
                    px(layout.focus_line),
                )?;
                outline.SetOffset(point(-reach, -reach))?;
                ring.Children()?.InsertAtTop(&outline)?;
                children.InsertAtTop(&ring)?;
                self.layers.push((At::Picture(k), true, ring));
            }
            if picture.current {
                let check = px(places.check);
                let badge = self.gfx.fill(self.content.mark, check, check)?;
                badge.SetClip(&self.gfx.rounded_clip(check, check, check / 2.0)?)?;
                badge.SetOffset(point(side - check, side - check))?;
                children.InsertAtTop(&badge)?;
                // SignInLayout.IconSize.
                let icon = px(layout.field_icon);
                let mark = self.gfx.icon_stroked(
                    Icon::Check,
                    icon,
                    self.content.mark_ink,
                    CHECK_STROKE,
                )?;
                mark.place(
                    side - check + ((check - icon) / 2.0).round(),
                    side - check + ((check - icon) / 2.0).round(),
                )?;
                children.InsertAtTop(&mark.visual)?;
                drawn.push(mark);
            }
            root.InsertAtTop(&cell)?;
            self.marks.push((
                format!("picture{k}"),
                "button",
                picture.name.clone(),
                [x, y, side, side],
            ));
        }

        // The big picture and the name, centred in their column, between the grid's top and the safe bottom.
        let (left, width, size) = places.preview;
        let big = px(size);
        let name_line = px(layout.heading.line);
        let block = big + px(layout.gap_m) + name_line;
        let top = ((px(places.top) + px(places.bottom) - block) / 2.0).round();
        let column_x = px(left);
        let column_w = px(width);
        let cell = self.round(big)?;
        // Prepare each preview alongside its thumbnail so focus never decodes a file.
        self.previews.clear();
        for key in self
            .content
            .pictures
            .iter()
            .map(|p| &p.key)
            .chain(self.content.preview.iter())
            .chain(self.previewed.iter())
        {
            if !self.previews.contains_key(key) {
                let layer = self.gfx.compositor.CreateContainerVisual()?;
                self.pictures.add(&self.gfx, &layer, Some(key), big, None)?;
                cell.Children()?.InsertAtTop(&layer)?;
                self.previews.insert(key.clone(), layer);
            }
        }
        let big_x = column_x + ((column_w - big) / 2.0).round();
        cell.SetOffset(point(big_x, top))?;
        root.InsertAtTop(&cell)?;
        self.marks.push((
            "preview".into(),
            "image",
            "picture".into(),
            [big_x, top, big, big],
        ));
        let ink = if self.content.placeholder {
            color::QUATERNARY
        } else {
            color::PRIMARY
        };
        let name = text(
            &self.gfx,
            &self.content.name,
            Font::Semibold,
            layout.heading,
            name_line,
            ink,
            column_w,
        )?;
        let w = name.rect()?[2];
        name.place(
            column_x + ((column_w - w) / 2.0).round(),
            top + big + px(layout.gap_m),
        )?;
        root.InsertAtTop(&name.visual)?;
        self.marks
            .push(("name".into(), "text", "profile name".into(), name.rect()?));
        drawn.push(name);
        self._drawn = drawn;
        self.pictures.finish(&self.gfx, &self.files)?;
        self.show_focus()
    }

    pub fn trueline(&self) -> Option<String> {
        let layout = Layout::new(XBOX);
        let scale = scale_for(self.window, &XBOX);
        let size = (self.window.0 / scale, self.window.1 / scale);
        let mut screen = Screen::new("Rust choose a picture", &layout, size, false);
        for (id, kind, name, px) in &self.marks {
            let mut part = Part::new(
                id.as_str(),
                kind,
                name.as_str(),
                Rect::from_px(*px, scale, (0.0, 0.0)),
            );
            if id.starts_with("picture") {
                part = part.with("spaced", "pictures");
            }
            screen.push(part);
        }
        Some(screen.to_json())
    }
}
