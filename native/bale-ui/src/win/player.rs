//! The player's on-screen controls (PlayerPage.xaml TransportControls; TvPlayerScreen.kt TvPlayerIdleOverlay), drawn for
//! a host that keeps the video, the media pipeline and every decision: the scrim, the eyebrow and title, the timeline
//! bar with its chapter gaps and puck, the elapsed and remaining times, and the transport buttons.
//!
//! Cost during playback: nothing runs per frame. The page draws only when the host calls it. `set` and focus moves
//! draw the whole overlay (on a key or when the controls come up); `progress` (a few times a second while the controls
//! are up) moves the played bar and the puck, and redraws a time only when its text changed. While the controls are
//! hidden the page's visuals are hidden and `progress` only keeps the numbers.

use std::path::PathBuf;
use std::sync::Arc;

use windows::UI::Composition::{Compositor, ContainerVisual, SpriteVisual};
use windows_core::Result;
use windows_numerics::Vector2;

use super::gfx::{Drawn, Graphics, point};
use super::overlay::{Part as OverlayPart, Piece};
use super::pictures::Loader;
use super::shelf::{ShelfView, TitleStyle};
use super::system::{GpuMemory, Memory, UiThread};
use super::text::{Font, Text};
use crate::input::Action;
use crate::layout::{Layout, XBOX, scale_for};
use crate::log;
use crate::player::{At, Controls, Move};
use crate::shelf::Metrics as ShelfMetrics;
pub use crate::shelf::{
    Content as ShelfContent, Info as ShelfInfo, Pill as ShelfPill, Pills as ShelfPills, Shelf,
    Stats as ShelfStats, Tile as ShelfTile,
};
use crate::trueline::{Item as Part, Rect, Screen};

super::slot::page_slot!(PlayerView);

/// TvPlayerChrome.kt Paper and Ink, and the Skyline player styles' colours.
const PAPER: u32 = 0xFFED_EDED;
const INK: u32 = 0xFF0B_0B0C;
const QUIET: u32 = 0x99ED_EDED;
const DISC: u32 = 0x6100_0000;
const RING: u32 = 0x3DFF_FFFF;
const TRACK: u32 = 0x38FF_FFFF;
const GAP: u32 = 0xE000_0000;

/// The Skyline player styles, in epx (PlayerPage.xaml, Skyline.xaml SkylinePlayer*).
const SIDE: f32 = 48.0;
const BOTTOM: f32 = 27.0;
const ROW: f32 = 44.0;
const ROW_GAP: f32 = 16.0;
const CLOCK_GAP: f32 = 8.0;
const CLOCK_SIZE: f32 = 12.04;
const CLOCK_LINE: f32 = 15.48;
const BAR: f32 = 28.0;
const TITLE_GAP: f32 = 16.0;
const TITLE_SIZE: f32 = 23.22;
const TITLE_LINE: f32 = 28.38;
const EYEBROW_GAP: f32 = 4.0;
const EYEBROW_SIZE: f32 = 9.46;
const EYEBROW_LINE: f32 = 12.0;
/// XAML CharacterSpacing 140: thousandths of an em.
const EYEBROW_TRACKING: f32 = 0.14;
const SCRIM: f32 = 270.0;
/// The shelf's shade (ui-components.md §B.3 item 5): clear half-way up the picture, 82 % black from 55 % of the way
/// down to the bottom (the approved render's gradient), so the shelf's text is on dark ground.
const SHELF_SHADE: u32 = 0xD100_0000;
const SHELF_SHADE_FULL: f32 = 0.55;
/// The title block as drawn here, for the shelf's Info tab.
const TITLE: TitleStyle = TitleStyle {
    eyebrow_size: EYEBROW_SIZE,
    eyebrow_line: EYEBROW_LINE,
    eyebrow_gap: EYEBROW_GAP,
    tracking: EYEBROW_TRACKING,
    title_size: TITLE_SIZE,
    title_line: TITLE_LINE,
    eyebrow_ink: QUIET,
};
const BUTTON_GAP: f32 = 10.0;
const GLYPH: f32 = 20.0;
const PLAY_GLYPH: f32 = 22.0;
const PILL_LEFT: f32 = 13.0;
const PILL_RIGHT: f32 = 18.0;
const LABEL_GAP: f32 = 8.0;
const VALUE_OPACITY: f32 = 0.58;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Button {
    /// skip-back, play-pause, skip-forward, up-next, audio, subtitles, options, close.
    pub glyph: String,
    /// Shown beside the glyph on focus (labelled buttons only).
    pub label: String,
    /// The selection after the label on focus ("English", "Off").
    pub value: String,
    /// What Narrator says.
    pub name: String,
    /// In the right-hand group.
    pub right: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Content {
    pub eyebrow: String,
    pub title: String,
    pub buttons: Vec<Button>,
    /// Chapter starts as fractions of the bar.
    pub chapters: Vec<f32>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Progress {
    pub fraction: f32,
    pub elapsed: String,
    pub remaining: String,
    pub playing: bool,
    pub scrubbing: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Chosen(At),
    Nudge(bool),
    Focus(At, String),
}

/// What `progress` changes without drawing the rest.
struct Live {
    played: SpriteVisual,
    puck: SpriteVisual,
    puck_side: f32,
    track: (f32, f32, f32),
    clock: ContainerVisual,
    clock_y: f32,
    elapsed: Drawn,
    remaining: Drawn,
}

type Mark = (String, &'static str, String, [f32; 4]);

fn glyph_path(glyph: &str) -> &'static str {
    match glyph {
        "skip-back" | "skip-forward" => {
            "M12,5 V1 L7,6 L12,11 V7 C15.31,7 18,9.69 18,13 C18,16.31 15.31,19 12,19 C8.69,19 6,16.31 6,13 H4 C4,17.42 7.58,21 12,21 C16.42,21 20,17.42 20,13 C20,8.58 16.42,5 12,5 Z"
        }
        "pause" => "M6,19 H10 V5 H6 Z M14,5 V19 H18 V5 Z",
        "check" => "M9,16.17 L4.83,12 L3.41,13.41 L9,19 L21,7 L19.59,5.59 Z",
        "chevron-up" => "M7.41,15.41 L12,10.83 L16.59,15.41 L18,14 L12,8 L6,14 Z",
        "chevron-down" => "M7.41,8.59 L12,13.17 L16.59,8.59 L18,10 L12,16 L6,10 Z",
        "play" => "M8,5 V19 L19,12 Z",
        "up-next" => "M6,18 L14.5,12 L6,6 Z M16,6 V18 H18 V6 Z",
        "audio" => {
            "M3,9 V15 H7 L12,20 V4 L7,9 Z M16.5,12 C16.5,10.23 15.48,8.71 14,7.97 V16.02 C15.48,15.29 16.5,13.77 16.5,12 Z M14,3.23 V5.29 C16.89,6.15 19,8.83 19,12 C19,15.17 16.89,17.85 14,18.71 V20.77 C18.01,19.86 21,16.28 21,12 C21,7.72 18.01,4.14 14,3.23 Z"
        }
        "subtitles" => {
            "M20,4 H4 C2.9,4 2,4.9 2,6 V18 C2,19.1 2.9,20 4,20 H20 C21.1,20 22,19.1 22,18 V6 C22,4.9 21.1,4 20,4 Z M4,12 H8 V14 H4 Z M14,18 H4 V16 H14 Z M20,18 H16 V16 H20 Z M20,14 H10 V12 H20 Z"
        }
        "options" => {
            "M3,17 V19 H9 V17 Z M3,5 V7 H13 V5 Z M13,21 V19 H21 V17 H13 V15 H11 V21 Z M7,9 V11 H3 V13 H7 V15 H9 V9 Z M21,13 V11 H11 V13 Z M15,9 H17 V7 H21 V5 H17 V3 H15 Z"
        }
        _ => {
            "M19,6.41 L17.59,5 L12,10.59 L6.41,5 L5,6.41 L10.59,12 L5,17.59 L6.41,19 L12,13.41 L17.59,19 L19,17.59 L13.41,12 Z"
        }
    }
}

/// A Material glyph as an SVG document, filled in `color`; Skip forward is Skip back mirrored.
fn glyph_svg(glyph: &str, color: u32) -> String {
    let mirror = if glyph == "skip-forward" {
        r#" transform="translate(24,0) scale(-1,1)""#
    } else {
        ""
    };
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path{mirror} fill="#{:06X}" fill-opacity="{:.3}" d="{}"/></svg>"##,
        color & 0xFF_FFFF,
        f64::from(color >> 24) / 255.0,
        glyph_path(glyph)
    )
}

/// The open shelf as the page's stats report it.
pub struct ShelfReadout {
    pub tab: String,
    pub on_tab: bool,
    pub item: Option<usize>,
    /// The Stats page and the page count.
    pub page: Option<(usize, usize)>,
    /// The row's scroll target, epx.
    pub scroll: f32,
}

pub struct PlayerView {
    gfx: Graphics,
    ui: UiThread,
    events: Arc<dyn Fn(Event) + Send + Sync>,
    root: ContainerVisual,
    window: (f32, f32),
    content: Content,
    progress: Progress,
    model: Controls,
    active: bool,
    visible: bool,
    rebuilding: bool,
    live: Option<Live>,
    _drawn: Vec<Drawn>,
    marks: Vec<Mark>,
    /// Where each button was drawn, in pixels: the host's track menus open from one (`button_rect`).
    button_rects: Vec<[f32; 4]>,
    /// Over the controls, shown whether or not they are: the skip pill, the buffering pill and the Up Next card.
    overlay: Vec<OverlayPart>,
    buffering: bool,
    /// The Options shelf, while open (it takes the title block's place over the controls).
    shelf: Option<ShelfView>,
    shelf_loader: Option<Loader>,
    /// The timeline's top in pixels, as last drawn: the shelf sits above it.
    bar_top: f32,
}

impl PlayerView {
    pub fn new(
        compositor: &Compositor,
        root: &ContainerVisual,
        window: (f32, f32),
        fonts: &std::path::Path,
        ui: UiThread,
        events: Arc<dyn Fn(Event) + Send + Sync>,
    ) -> Result<Self> {
        // The page's root holds the controls (hidden while they are down) and, over them, the overlay parts.
        let controls = compositor.CreateContainerVisual()?;
        controls.SetIsVisible(false)?;
        root.Children()?.InsertAtTop(&controls)?;
        let overlay_root = compositor.CreateContainerVisual()?;
        root.Children()?.InsertAtTop(&overlay_root)?;
        let gfx = Graphics::new(compositor, fonts)?;
        let overlay = (0..9)
            .map(|_| OverlayPart::new(&gfx, &overlay_root))
            .collect::<Result<Vec<_>>>()?;
        Ok(Self {
            gfx,
            ui,
            events,
            root: controls,
            window,
            content: Content::default(),
            progress: Progress::default(),
            model: Controls::default(),
            active: true,
            visible: false,
            rebuilding: false,
            live: None,
            _drawn: Vec::new(),
            marks: Vec::new(),
            button_rects: Vec::new(),
            overlay,
            buffering: false,
            shelf: None,
            shelf_loader: None,
            bar_top: 0.0,
        })
    }

    /// The overlay parts (skip pill, buffering pill, Up Next card), each drawn again only when it changed; an empty
    /// part is not shown.
    pub fn set_overlay(&mut self, parts: Vec<Vec<Piece>>) -> Result<()> {
        let scale = self.scale();
        let buffering = parts
            .iter()
            .flatten()
            .any(|p| matches!(p, Piece::LoadingBar { timeline: true, .. }));
        if buffering != self.buffering {
            self.buffering = buffering;
            self.redraw()?;
        }
        for (part, pieces) in self.overlay.iter_mut().zip(parts) {
            Self::set_overlay_part(&self.gfx, &self.ui, part, pieces, scale)?;
        }
        Ok(())
    }

    /// Natural advance or wrapped height, using the overlay's own font and pixel rounding.
    pub fn measure(
        &self,
        text: &str,
        size: f32,
        weight: u32,
        width: f32,
        line: f32,
    ) -> Result<f32> {
        let scale = self.scale();
        let style = Text {
            text,
            size: size * scale,
            font: match weight {
                500 => Font::Medium,
                600 => Font::Semibold,
                _ => Font::Regular,
            },
            max_width: (width * scale).max(1.),
            line: (line * scale).round(),
            max_lines: 512,
            color: PAPER,
            spacing: 0.,
        };
        let pixels = if width > 0. {
            self.gfx.text_height(&style)?
        } else {
            self.gfx.advance(&style)?
        };
        Ok(pixels / scale)
    }

    fn set_overlay_part(
        gfx: &Graphics,
        ui: &UiThread,
        part: &mut OverlayPart,
        pieces: Vec<Piece>,
        scale: f32,
    ) -> Result<()> {
        if pieces
            .iter()
            .any(|piece| matches!(piece, Piece::Picture { .. }))
        {
            let notify = ui.clone();
            part.enable_pictures(move || {
                notify.post_idle(|| {
                    with("overlay pictures", |view| {
                        for part in &mut view.overlay {
                            part.show_pictures(&view.gfx)?;
                        }
                        Ok(())
                    });
                });
            })?;
        }
        part.set(gfx, pieces, scale)
    }

    pub fn up_next_still_loaded(&self) -> bool {
        self.overlay[2].picture_loaded()
    }

    pub fn overlay_shown(&self) -> bool {
        self.overlay.iter().any(|part| !part.is_empty())
    }

    /// Opens, changes or (with none) closes the Options shelf. Opening and closing draw the controls again (the title
    /// block gives way, the shade deepens, the Options disc shows focus); a change draws only the shelf.
    pub fn set_shelf(&mut self, shelf: Option<Shelf>) -> Result<()> {
        let Some(shelf) = shelf else {
            if let Some(mut view) = self.shelf.take() {
                view.remove()?;
                self.shelf_loader = None;
                self.redraw()?;
            }
            return Ok(());
        };
        if self.shelf.is_none() {
            self.shelf = Some(ShelfView::new(&self.gfx, &self.root)?);
            self.shelf_model(shelf);
            return self.redraw();
        }
        self.shelf_model(shelf);
        self.draw_shelf()
    }

    fn shelf_model(&mut self, shelf: Shelf) {
        if let Some(view) = &mut self.shelf {
            view.stage(shelf);
        }
    }

    fn draw_shelf(&mut self) -> Result<()> {
        if !self.visible {
            return Ok(());
        }
        let scale = self.scale();
        let (window, bar_top) = (self.window, self.bar_top);
        let Some(view) = &mut self.shelf else {
            return Ok(());
        };
        view.attach(&self.root)?;
        view.draw(
            &self.gfx,
            &Layout::new(XBOX),
            scale,
            window,
            bar_top,
            &TITLE,
        )
    }

    /// The file of chapter picture `key` (none: it can't be had); decoded at its thumbnail's size.
    pub fn shelf_picture(&mut self, key: &str, path: Option<PathBuf>) -> Result<()> {
        if self.shelf.is_none() {
            return Ok(());
        }
        if self.shelf_loader.is_none() {
            let notify = self.ui.clone();
            self.shelf_loader = Some(
                Loader::new(move || {
                    notify.post_idle(|| {
                        with("shelf pictures", PlayerView::show_shelf_pictures);
                    });
                })
                .map_err(|error| {
                    windows_core::Error::new(windows::Win32::Foundation::E_FAIL, error.to_string())
                })?,
            );
        }
        let m = ShelfMetrics::new(&Layout::new(XBOX));
        let scale = self.scale();
        let size = (
            (m.tile_width * scale).round() as u32,
            (m.tile_height * scale).round() as u32,
        );
        if let (Some(view), Some(loader)) = (&mut self.shelf, &mut self.shelf_loader) {
            view.want(loader, key, path.as_deref(), size);
        }
        Ok(())
    }

    fn show_shelf_pictures(&mut self) -> Result<()> {
        let mut shown = false;
        while let Some((id, pixels)) = self.shelf_loader.as_ref().and_then(Loader::take_finished) {
            if let Some(view) = &mut self.shelf {
                shown |= view.picture(&self.gfx, id, pixels)?;
            }
        }
        if shown {
            self.draw_shelf()?;
        }
        Ok(())
    }

    /// The open shelf for the page's stats: tab, focus on the tab line, focused item, Stats page and pages, row scroll.
    pub fn shelf_stats(&self) -> Option<ShelfReadout> {
        let view = self.shelf.as_ref()?;
        let shelf = view.shelf();
        let page = match &shelf.content {
            ShelfContent::Stats(stats) => Some((stats.page, stats.pages)),
            _ => None,
        };
        Some(ShelfReadout {
            tab: shelf.tabs.get(shelf.tab).cloned().unwrap_or_default(),
            on_tab: shelf.on_tab,
            item: shelf.item,
            page,
            scroll: view.scroll(),
        })
    }

    fn send(&self, event: Event) {
        let events = self.events.clone();
        self.ui.post(move || events(event));
    }

    fn primary(&self) -> usize {
        self.content
            .buttons
            .iter()
            .position(|b| b.glyph == "play-pause")
            .unwrap_or(0)
    }

    pub fn set(&mut self, content: Content) -> Result<()> {
        if content == self.content {
            return Ok(());
        }
        self.content = content;
        self.model.set(self.content.buttons.len(), self.primary());
        self.redraw()
    }

    /// Shows or hides the controls. Hidden, nothing is drawn or updated.
    pub fn set_visible(&mut self, visible: bool) -> Result<()> {
        if visible == self.visible {
            return Ok(());
        }
        self.visible = visible;
        self.root.SetIsVisible(visible)?;
        if visible {
            self.draw()?;
            self.tell();
        } else {
            // Nothing kept on screen while hidden: the visuals go until the controls come up again.
            self.root.Children()?.RemoveAll()?;
            self.live = None;
            self._drawn.clear();
        }
        Ok(())
    }

    /// The position as it is now. Only the bar, the puck and a changed time are touched; a change of play state or of
    /// scrubbing (a key or a pause) draws the overlay again.
    pub fn progress(&mut self, progress: Progress) -> Result<()> {
        if progress == self.progress {
            return Ok(());
        }
        let whole = progress.playing != self.progress.playing
            || progress.scrubbing != self.progress.scrubbing;
        let texts = (
            progress.elapsed != self.progress.elapsed,
            progress.remaining != self.progress.remaining,
        );
        self.progress = progress;
        if !self.visible {
            return Ok(());
        }
        if whole || self.live.is_none() {
            self.draw()?;
            if whole {
                self.tell();
            }
            return Ok(());
        }
        self.move_bar()?;
        if texts.0 || texts.1 {
            self.draw_times(texts.0, texts.1)?;
        }
        Ok(())
    }

    fn redraw(&mut self) -> Result<()> {
        if self.visible {
            self.draw()?;
        }
        Ok(())
    }

    pub fn focus(&mut self, at: At) -> Result<()> {
        if self.model.focus(at) {
            self.redraw()?;
            self.tell();
        }
        Ok(())
    }

    /// Button `index`'s rect as drawn (left, top, width, height), each a fraction of the window width: the host hangs a
    /// track menu from it (ui-components §B.3 item 3). None while hidden or for a button not drawn.
    pub fn button_rect(&self, index: usize) -> Option<[f32; 4]> {
        let width = self.window.0;
        if !self.visible || width <= 0.0 {
            return None;
        }
        Some(self.button_rects.get(index)?.map(|value| value / width))
    }

    pub fn input(&mut self, action: Action) -> Result<Move> {
        let moved = self.model.apply(action);
        match moved {
            Move::Moved => {
                self.redraw()?;
                self.tell();
            }
            Move::Chosen(at) => self.send(Event::Chosen(at)),
            Move::Nudge(forward) => self.send(Event::Nudge(forward)),
            _ => {}
        }
        Ok(moved)
    }

    fn name_of(&self, at: At) -> String {
        match at {
            At::Bar => "Timeline".into(),
            At::Button(i) => match self.content.buttons.get(i) {
                Some(b) if b.glyph == "play-pause" => if self.progress.playing {
                    "Pause"
                } else {
                    "Play"
                }
                .into(),
                Some(b) => b.name.clone(),
                None => String::new(),
            },
        }
    }

    fn tell(&self) {
        let at = self.model.at();
        self.send(Event::Focus(at, self.name_of(at)));
    }

    pub fn at(&self) -> At {
        self.model.at()
    }

    pub fn focus_name(&self) -> String {
        self.name_of(self.model.at())
    }

    pub fn is_visible(&self) -> bool {
        self.visible
    }

    pub fn set_active(&mut self, active: bool) -> Result<()> {
        if active != self.active {
            self.active = active;
            self.redraw()?;
        }
        Ok(())
    }

    pub fn resize(&mut self, window: (f32, f32)) -> Result<()> {
        if window != self.window {
            self.window = window;
            let scale = self.scale();
            for part in &mut self.overlay {
                let pieces = part.reset()?;
                Self::set_overlay_part(&self.gfx, &self.ui, part, pieces, scale)?;
            }
            self.redraw()?;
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
            log::write("graphics device lost: rebuilding the player controls");
            self.rebuilding = true;
            self.ui.post_idle(|| {
                with("rebuild", PlayerView::rebuild);
            });
        }
    }

    pub fn rebuild(&mut self) -> Result<()> {
        self.rebuilding = false;
        self.root.Children()?.RemoveAll()?;
        self.live = None;
        self.gfx.recreate_device()?;
        for part in &mut self.overlay {
            part.clear_picture();
        }
        // The overlay is drawn again as it was, on the new device.
        let scale = self.scale();
        for part in &mut self.overlay {
            let pieces = part.reset()?;
            Self::set_overlay_part(&self.gfx, &self.ui, part, pieces, scale)?;
        }
        // The shelf's pictures were on the old device: it starts again with plain tiles.
        if let Some(mut view) = self.shelf.take() {
            let shelf = view.shelf().clone();
            view.remove()?;
            self.shelf_loader = None;
            let mut fresh = ShelfView::new(&self.gfx, &self.root)?;
            fresh.stage(shelf);
            self.shelf = Some(fresh);
        }
        self.redraw()
    }

    pub fn trim(&self) {
        self.gfx.trim();
    }

    pub fn memory(&self) -> Memory {
        self.gfx.memory()
    }

    pub fn gpu_memory(&self) -> Result<GpuMemory> {
        self.gfx.gpu_memory()
    }

    fn scale(&self) -> f32 {
        scale_for(self.window, &XBOX)
    }

    fn line(&self, text: &str, font: Font, size: f32, line: f32, ink: u32) -> Result<Drawn> {
        let scale = self.scale();
        self.gfx.text(&Text {
            text,
            font,
            size: size * scale,
            line: (line * scale).round(),
            color: ink,
            max_width: (self.window.0 - 2.0 * SIDE * scale).max(1.0),
            max_lines: 1,
            spacing: 0.0,
        })
    }

    fn move_bar(&self) -> Result<()> {
        let Some(live) = &self.live else {
            return Ok(());
        };
        let (left, width, height) = live.track;
        let fraction = self.progress.fraction.clamp(0.0, 1.0);
        live.played.SetSize(Vector2 {
            X: (width * fraction).round(),
            Y: height,
        })?;
        let x = left + (width * fraction).round() - live.puck_side / 2.0;
        let y = live.puck.Offset()?.Y;
        live.puck.SetOffset(point(x.round(), y))?;
        Ok(())
    }

    fn shadow(&self, line: &Drawn) -> Result<()> {
        self.gfx.shadowed(
            line,
            &super::landing::art_shades(
                &crate::layout::Layout::new(crate::layout::XBOX),
                self.scale(),
            ),
        )
    }

    fn draw_times(&mut self, elapsed: bool, remaining: bool) -> Result<()> {
        let scale = self.scale();
        let px = |epx: f32| (epx * scale).round();
        let right = self.window.0 - px(SIDE);
        let made = (
            if elapsed {
                Some(self.line(
                    &self.progress.elapsed,
                    Font::Semibold,
                    CLOCK_SIZE,
                    CLOCK_LINE,
                    PAPER,
                )?)
            } else {
                None
            },
            if remaining {
                Some(self.line(
                    &self.progress.remaining,
                    Font::Semibold,
                    CLOCK_SIZE,
                    CLOCK_LINE,
                    QUIET,
                )?)
            } else {
                None
            },
        );
        for line in [made.0.as_ref(), made.1.as_ref()].into_iter().flatten() {
            self.shadow(line)?;
        }
        let Some(live) = &mut self.live else {
            return Ok(());
        };
        let children = live.clock.Children()?;
        if let Some(text) = made.0 {
            let _ = children.Remove(&live.elapsed.visual);
            text.place(px(SIDE), live.clock_y)?;
            children.InsertAtTop(&text.visual)?;
            live.elapsed = text;
        }
        if let Some(text) = made.1 {
            let _ = children.Remove(&live.remaining.visual);
            let w = text.rect()?[2];
            text.place(right - w, live.clock_y)?;
            children.InsertAtTop(&text.visual)?;
            live.remaining = text;
        }
        Ok(())
    }

    /// A glyph `side` pixels square in `color`.
    fn glyph(&self, glyph: &str, side: f32, color: u32) -> Result<Drawn> {
        let svg = glyph_svg(glyph, color);
        self.gfx.svg(svg.as_bytes(), side as u32)
    }

    fn draw(&mut self) -> Result<()> {
        self.root.Children()?.RemoveAll()?;
        self.marks.clear();
        self.live = None;
        let scale = self.scale();
        let px = |epx: f32| (epx * scale).round();
        let root = self.root.Children()?;
        let mut drawn = Vec::new();
        let (width, height) = self.window;
        let left = px(SIDE);
        let right = width - px(SIDE);
        let platform_h = height / scale;
        let row_top = platform_h - BOTTOM - ROW;
        let clock_top = row_top - ROW_GAP - CLOCK_LINE;
        let bar_top = clock_top - CLOCK_GAP - BAR;
        let title_top = bar_top - TITLE_GAP - TITLE_LINE;
        let eyebrow_top = title_top - EYEBROW_GAP - EYEBROW_LINE;
        // Without focus (a track menu has it) no button looks focused. While the shelf is open the Options disc does.
        let shelf_open = self.shelf.is_some();
        let options = self
            .content
            .buttons
            .iter()
            .position(|b| b.glyph == "options");
        let focus = if shelf_open {
            options.map(At::Button)
        } else {
            self.active.then(|| self.model.at())
        };
        self.bar_top = px(bar_top);

        // The scrim: black from clear to 86 %, under everything.
        let scrim = if shelf_open {
            let shade = (height / 2.0).round();
            let scrim = self.gfx.gradient(
                &[
                    (0.0, 0x0000_0000),
                    (SHELF_SHADE_FULL, SHELF_SHADE),
                    (1.0, SHELF_SHADE),
                ],
                true,
                width,
                height - shade,
            )?;
            scrim.SetOffset(point(0.0, shade))?;
            scrim
        } else {
            let scrim = self.gfx.gradient(
                &[(0.0, 0x0000_0000), (0.56, 0x8C00_0000), (1.0, 0xDB00_0000)],
                true,
                width,
                px(SCRIM),
            )?;
            scrim.SetOffset(point(0.0, height - px(SCRIM)))?;
            scrim
        };
        root.InsertAtTop(&scrim)?;

        // The eyebrow and the title (the shelf takes their place while open).
        if !shelf_open && !self.content.eyebrow.is_empty() {
            let eyebrow = self.gfx.text(&Text {
                text: &self.content.eyebrow,
                font: Font::Semibold,
                size: EYEBROW_SIZE * scale,
                line: px(EYEBROW_LINE),
                color: QUIET,
                max_width: right - left,
                max_lines: 1,
                spacing: EYEBROW_TRACKING * EYEBROW_SIZE * scale,
            })?;
            self.shadow(&eyebrow)?;
            eyebrow.place(left, px(eyebrow_top))?;
            root.InsertAtTop(&eyebrow.visual)?;
            self.marks
                .push(("eyebrow".into(), "text", "eyebrow".into(), eyebrow.rect()?));
            drawn.push(eyebrow);
        }
        if !shelf_open {
            let title = self.line(
                &self.content.title,
                Font::Bold,
                TITLE_SIZE,
                TITLE_LINE,
                PAPER,
            )?;
            self.shadow(&title)?;
            title.place(left, px(title_top))?;
            root.InsertAtTop(&title.visual)?;
            self.marks
                .push(("title".into(), "text", "title".into(), title.rect()?));
            drawn.push(title);
        }

        // The bar: 4 high, 5 focused, 7 while scrubbing; chapter starts are 2 px gaps; the puck 15, 21 focused.
        let on_bar = focus == Some(At::Bar);
        let track_h = px(if self.progress.scrubbing {
            7.0
        } else if on_bar {
            5.0
        } else {
            4.0
        });
        let track_w = right - left;
        let centre = px(bar_top + BAR / 2.0);
        let track_y = (centre - track_h / 2.0).round();
        let radius = px(3.5).min(track_h / 2.0);
        let back = self.gfx.fill(TRACK, track_w, track_h)?;
        back.SetClip(&self.gfx.rounded_clip(track_w, track_h, radius)?)?;
        back.SetOffset(point(left, track_y))?;
        if !self.buffering {
            root.InsertAtTop(&back)?;
        }
        let fraction = self.progress.fraction.clamp(0.0, 1.0);
        let played = self
            .gfx
            .fill(PAPER, (track_w * fraction).round(), track_h)?;
        played.SetClip(&self.gfx.rounded_clip(track_w, track_h, radius)?)?;
        played.SetOffset(point(left, track_y))?;
        if !self.buffering {
            root.InsertAtTop(&played)?;
        }
        let gap_w = px(2.0);
        for &start in &self.content.chapters {
            let gap = self.gfx.fill(GAP, gap_w, track_h)?;
            gap.SetOffset(point(
                (left + track_w * start - gap_w / 2.0).round(),
                track_y,
            ))?;
            if !self.buffering {
                root.InsertAtTop(&gap)?;
            }
        }
        let puck_side = px(if on_bar { 21.0 } else { 15.0 });
        let puck = self.gfx.fill(PAPER | 0xFF00_0000, puck_side, puck_side)?;
        puck.SetClip(
            &self
                .gfx
                .rounded_clip(puck_side, puck_side, puck_side / 2.0)?,
        )?;
        puck.SetOffset(point(
            (left + (track_w * fraction).round() - puck_side / 2.0).round(),
            (centre - puck_side / 2.0).round(),
        ))?;
        if !self.buffering {
            root.InsertAtTop(&puck)?;
        }
        self.marks.push((
            "bar".into(),
            "button",
            "Timeline".into(),
            [left, px(bar_top), track_w, px(BAR)],
        ));

        // The times, in their own container so a new second redraws only its text.
        let clock = self.gfx.compositor.CreateContainerVisual()?;
        let clock_y = px(clock_top);
        let elapsed = self.line(
            &self.progress.elapsed,
            Font::Semibold,
            CLOCK_SIZE,
            CLOCK_LINE,
            PAPER,
        )?;
        self.shadow(&elapsed)?;
        elapsed.place(left, clock_y)?;
        let remaining = self.line(
            &self.progress.remaining,
            Font::Semibold,
            CLOCK_SIZE,
            CLOCK_LINE,
            QUIET,
        )?;
        let w = remaining.rect()?[2];
        self.shadow(&remaining)?;
        remaining.place(right - w, clock_y)?;
        clock.Children()?.InsertAtTop(&elapsed.visual)?;
        clock.Children()?.InsertAtTop(&remaining.visual)?;
        root.InsertAtTop(&clock)?;

        // The buttons: 44 discs, black 38 % with a white 24 % ring; on focus Paper with an Ink glyph, and a labelled
        // button widens into a pill with its label (and value).
        let row_y = px(row_top);
        let size = px(ROW);
        self.button_rects.clear();
        let mut built = Vec::new();
        for (i, button) in self.content.buttons.iter().enumerate() {
            let focused = focus == Some(At::Button(i));
            let ink = if focused { INK } else { PAPER };
            let visual = self.gfx.compositor.CreateContainerVisual()?;
            let labelled = !button.label.is_empty();
            let mut parts = Vec::new();
            let glyph_name = match button.glyph.as_str() {
                "play-pause" if self.progress.playing => "pause",
                "play-pause" => "play",
                other => other,
            };
            let glyph_side = px(if button.glyph == "play-pause" {
                PLAY_GLYPH
            } else {
                GLYPH
            });
            let glyph = self.glyph(glyph_name, glyph_side, ink)?;
            let mut w = size;
            if focused && labelled {
                let mut x = px(PILL_LEFT);
                glyph.place(x, ((size - glyph_side) / 2.0).round())?;
                x += glyph_side + px(LABEL_GAP);
                let label =
                    self.line(&button.label, Font::Semibold, CLOCK_SIZE, CLOCK_LINE, ink)?;
                let r = label.rect()?;
                label.place(x, ((size - r[3]) / 2.0).round())?;
                x += r[2];
                parts.push(label);
                if !button.value.is_empty() {
                    x += px(LABEL_GAP);
                    let alpha = ((f32::from(0xFF_u8) * VALUE_OPACITY).round() as u32) << 24;
                    let value = self.line(
                        &button.value,
                        Font::Medium,
                        CLOCK_SIZE,
                        CLOCK_LINE,
                        alpha | (ink & 0xFF_FFFF),
                    )?;
                    let r = value.rect()?;
                    value.place(x, ((size - r[3]) / 2.0).round())?;
                    x += r[2];
                    parts.push(value);
                }
                w = (x + px(PILL_RIGHT)).max(size);
            } else {
                let at = ((size - glyph_side) / 2.0).round();
                glyph.place(at, at)?;
            }
            parts.insert(0, glyph);
            if matches!(button.glyph.as_str(), "skip-back" | "skip-forward") {
                // The seconds inside the arrow: 6.5 bold, 3 down from the centre.
                let seconds = if button.glyph == "skip-back" {
                    "10"
                } else {
                    "30"
                };
                let number = self.gfx.text(&Text {
                    text: seconds,
                    font: Font::Bold,
                    size: 6.5 * scale,
                    line: px(9.0),
                    color: ink,
                    max_width: size,
                    max_lines: 1,
                    spacing: 0.0,
                })?;
                let r = number.rect()?;
                number.place(
                    ((size - r[2]) / 2.0).round(),
                    ((size - r[3]) / 2.0 + px(1.5)).round(),
                )?;
                parts.push(number);
            }
            let children = visual.Children()?;
            let disc = self.gfx.fill(if focused { PAPER } else { DISC }, w, size)?;
            disc.SetClip(&self.gfx.rounded_clip(w, size, size / 2.0)?)?;
            children.InsertAtTop(&disc)?;
            if !focused {
                children.InsertAtTop(&self.gfx.outline_in(
                    RING,
                    w,
                    size,
                    size / 2.0,
                    px(1.0).max(1.0),
                )?)?;
            }
            for part in &parts {
                children.InsertAtTop(&part.visual)?;
            }
            drawn.extend(parts);
            built.push((visual, w, button.right));
        }
        let gap = px(BUTTON_GAP);
        let mut x = left;
        let right_total: f32 = built.iter().filter(|b| b.2).map(|b| b.1 + gap).sum::<f32>()
            - if built.iter().any(|b| b.2) { gap } else { 0.0 };
        let mut rx = right - right_total;
        for (i, (visual, w, on_right)) in built.into_iter().enumerate() {
            let bx = if on_right {
                let at = rx;
                rx += w + gap;
                at
            } else {
                let at = x;
                x += w + gap;
                at
            };
            visual.SetOffset(point(bx, row_y))?;
            root.InsertAtTop(&visual)?;
            self.button_rects.push([bx, row_y, w, size]);
            self.marks.push((
                format!("button{i}"),
                "button",
                self.name_of(At::Button(i)),
                [bx, row_y, w, size],
            ));
        }
        self.live = Some(Live {
            played,
            puck,
            puck_side,
            track: (left, track_w, track_h),
            clock,
            clock_y,
            elapsed,
            remaining,
        });
        self._drawn = drawn;
        self.draw_shelf()
    }

    pub fn trueline(&self) -> Option<String> {
        let layout = Layout::new(XBOX);
        let scale = self.scale();
        let size = (self.window.0 / scale, self.window.1 / scale);
        let mut screen = Screen::new("Rust player controls", &layout, size, false);
        for (id, kind, name, px) in &self.marks {
            screen.push(Part::new(
                id.as_str(),
                kind,
                name.as_str(),
                Rect::from_px(*px, scale, (0.0, 0.0)),
            ));
        }
        Some(screen.to_json())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glyphs_are_svg_in_their_colour() {
        let svg = glyph_svg("skip-forward", 0x99ED_EDED);
        assert!(svg.contains(r##"fill="#EDEDED""##));
        assert!(svg.contains("fill-opacity=\"0.600\""));
        assert!(svg.contains("scale(-1,1)"));
        assert!(!glyph_svg("play", PAPER).contains("scale"));
    }
}
