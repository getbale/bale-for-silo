//! Settings (ui-pages.md B.2 item 8): the page title, the category column in the first quarter, the focused
//! category's rows (label, value, ›) in groups under small headers, and the focused row's description on the bottom
//! safe edge. The list scrolls with focus above the description, faded at its edges as the XAML VerticalListFadeHost,
//! and never covers the description.
//!
//! The host owns every setting: it gives the categories and their lines as they are now, opens its own panels when a
//! row is chosen, and puts focus back on the row when they close. A row's look (destructive, locked) and its
//! description (a locked row's reason) come from the host.

use std::sync::Arc;

use windows::UI::Composition::{Compositor, ContainerVisual, Visual};
use windows_core::{Interface, Result};
use windows_numerics::Vector2;

use super::accent::{AccentData, AccentView, Outcome};
use super::gfx::{Drawn, EdgeFade, Fade, Graphics, point};
use super::motion::Motion;
use super::system::{GpuMemory, Memory, UiThread};
use super::text::{Font, Text};
use crate::icon::Icon;
use crate::input::Action;
use crate::layout::{Layout, XBOX, color, scale_for, timing};
use crate::log;
use crate::settings::{Choice, ChoiceMove, Move, Settings, Shown, scroll_to};
use crate::trueline::{Item as Part, Rect, Screen};

super::slot::page_slot!(SettingsView);

/// ui-tokens: a row at rest is white 6 %, a selected category white 14 %.
const REST_FILL: f32 = 0.06;
const SELECTED_FILL: f32 = 0.14;
/// §2.2 Destructive, on the dark row and on the focused white row.
const DESTRUCTIVE_ON_DARK: u32 = 0xFFFF_6B78;
const DESTRUCTIVE_ON_LIGHT: u32 = 0xFFD2_2F3F;
/// The tertiary text colour.
const TERTIARY: u32 = 0xFFC8_CCD2;
/// PM-Settings-4: a locked row's opacity, and with focus.
const LOCKED: f32 = 0.40;
const LOCKED_FOCUSED: f32 = 0.55;
/// The dialog scrim's opacity and the dialog surface (ui-tokens `dialog`).
const DIALOG_SCRIM: f32 = 0.62;
const DIALOG_SURFACE: u32 = 0xFF1B_1D22;
/// The description's lines (ui-tokens `settings.description_lines`).
const DESCRIPTION_LINES: usize = 2;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub label: String,
    pub value: String,
    /// Opens a panel: the › after the value.
    pub chevron: bool,
    pub destructive: bool,
    pub locked: bool,
    /// For the focused row: what it does, or on a locked row what unlocks it.
    pub description: String,
    /// Change account's row instead of a Settings row: the value is its caption ("N profiles", "Sign in again").
    pub account: Option<Account>,
}

/// An account row's marks (ui-pages.md B.2 item 10, Change account).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Account {
    /// The username's initial in the circle; None draws `plus` ("Add an account").
    pub initial: Option<String>,
    /// The open account: the check.
    pub current: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Line {
    /// A group's small header (shown upper case).
    Header(String),
    Row(Row),
    /// A row's result under it (a speed test's line, an error), wrapping.
    Result(String),
    /// The subtitle sample line (Subtitles › Look).
    Sample(String, Option<Look>),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Category {
    pub label: String,
    /// A `plus` before the label (Change account's "Add a server").
    pub plus: bool,
    pub lines: Vec<Line>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Content {
    pub title: String,
    /// One column, no category list (Settings › Accounts, ui-pages.md B.2 item 8): the title on the grid pages'
    /// title line, the rows from their first line, 60 % of the content wide; Left does nothing and Up from the first
    /// row leaves.
    pub single: bool,
    /// Change account (ui-pages.md B.2 item 10): servers as the categories, their accounts as the rows; Up from a
    /// first row leaves, Select on a server with no rows is a choice, Right enters the open account.
    pub accounts: bool,
    pub categories: Vec<Category>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// An option of the choice panel was chosen: it closed; store it.
    Chosen { index: usize },
    /// Focus moved to an option of the choice panel.
    ChoiceFocus { index: usize, name: String },
    /// Back closed the choice panel with nothing changed.
    ChoiceClosed,
    /// Focus moved to an accent swatch named so.
    AccentFocus { name: String },
    /// A strip swatch was chosen (the chooser closed): store it.
    AccentChosen { index: usize },
    /// A custom colour was chosen (the panel and the chooser closed): store it.
    AccentCustom { index: usize },
    /// Back closed the accent chooser with nothing changed.
    AccentClosed,
    /// A row was chosen.
    Select { category: usize, row: usize },
    /// A category with no rows was chosen (Change account's "Add a server").
    SelectCategory { category: usize },
    /// Focus moved to a category.
    CategoryFocus { index: usize, name: String },
    /// Focus moved to a row.
    RowFocus {
        category: usize,
        row: usize,
        name: String,
    },
}

#[derive(Clone, Debug)]
pub struct Where {
    pub category: usize,
    pub row: Option<usize>,
    pub offset: f32,
    pub lines: usize,
}

/// A part of a line for Trueline: kind, name, pixels in the line, and its letters (as [`Piece`]).
type Mark = (
    &'static str,
    &'static str,
    [f32; 4],
    Option<([f32; 4], [f32; 4])>,
);

/// A drawn line of the list, at `top` in the list's content (epx).
struct LineView {
    visual: ContainerVisual,
    _drawn: Vec<Drawn>,
    top: f32,
    height: f32,
    /// Its row number among the category's rows, for a row.
    row: Option<usize>,
    /// For Trueline: what it is and its parts in pixels in the line.
    marks: Vec<Mark>,
}

struct Scene {
    layout: Layout,
    category_icons: Vec<Drawn>,
    single: bool,
    scale: f32,
    _title: Drawn,
    title_rect: [f32; 4],
    categories: ContainerVisual,
    category_views: Vec<(ContainerVisual, Vec<Piece>)>,
    /// The list's clip, its picture source and the scrolled content.
    clip: ContainerVisual,
    list: ContainerVisual,
    lines: Vec<LineView>,
    /// The category the lines are drawn for.
    lines_of: usize,
    extent: f32,
    fades: [EdgeFade; 2],
    description: ContainerVisual,
    _description: Option<Drawn>,
    description_rect: Option<[f32; 4]>,
}

pub struct SettingsView {
    gfx: Graphics,
    motion: Motion,
    ui: UiThread,
    events: Arc<dyn Fn(Event) + Send + Sync>,
    content: Content,
    model: Settings,
    active: bool,
    root: ContainerVisual,
    window: (f32, f32),
    scene: Option<Scene>,
    offset: f32,
    told: Option<(usize, Option<usize>)>,
    /// The focus the categories and the rows were last drawn with.
    drawn: Option<(usize, Option<usize>, bool)>,
    rebuilding: bool,
    /// The open choice panel: what it shows, its focus, and its visuals.
    choice: Option<(ChoiceData, Choice)>,
    choice_scene: Option<ChoiceScene>,
    accent: Option<AccentView>,
}

/// What a choice panel shows (ui-pages.md B.2 item 8, PM-Settings-2).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChoiceData {
    pub title: String,
    pub hint: String,
    pub options: Vec<String>,
    /// The current value's option, if any: it has the check, and focus starts on it.
    pub selected: Option<usize>,
    /// A subtitle look picker's preview for each option (empty: no preview), shown above the options for the focused
    /// one.
    pub previews: Vec<Look>,
    /// The preview's text.
    pub sample: String,
}

/// Where the sample's cue sits (subtitle-appearance.json position).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Position {
    #[default]
    Bottom,
    LowerThird,
    Top,
}

/// The caption sample's look, as SettingsPage.PaintSubtitlePreview draws it: epx size, ARGB colours.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look {
    pub font: String,
    pub size: f32,
    pub color: u32,
    /// The outline (four copies a pixel off each diagonal), when it shows.
    pub outline: Option<u32>,
    /// The box behind the text, when the background style is Box.
    pub fill: Option<u32>,
    pub position: Position,
}

/// The XAML preview's gradient, its corner to corner (Skyline.xaml SkylineSettingsSubtitlePreviewStyle).
const SAMPLE_TOP: u32 = 0xFF55_575A;
const SAMPLE_BOTTOM: u32 = 0xFF10_1113;

/// The family names the sample has used: DirectWrite formats key on a `&'static str`, and there are a handful.
fn family(name: &str) -> &'static str {
    thread_local! {
        static NAMES: std::cell::RefCell<Vec<&'static str>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    NAMES.with_borrow_mut(|names| {
        if let Some(&found) = names.iter().find(|n| **n == name) {
            return found;
        }
        let leaked: &'static str = Box::leak(name.to_owned().into_boxed_str());
        names.push(leaked);
        leaked
    })
}

/// The sample panel `width` × 2 buttons (the preview's gradient, button radius) with `text` in `look`, or in plain
/// semibold body text without one: centred across, at the look's position.
fn draw_sample(
    gfx: &Graphics,
    layout: &Layout,
    scale: f32,
    width: f32,
    text: &str,
    look: Option<&Look>,
) -> Result<(ContainerVisual, Vec<Drawn>)> {
    let px = |epx: f32| (epx * scale).round();
    let height = px(2.0 * layout.button_height);
    let visual = gfx.compositor.CreateContainerVisual()?;
    visual.SetSize(Vector2 {
        X: width,
        Y: height,
    })?;
    let brush = gfx.compositor.CreateLinearGradientBrush()?;
    brush.SetStartPoint(Vector2 { X: 0.0, Y: 0.0 })?;
    brush.SetEndPoint(Vector2 { X: 1.0, Y: 1.0 })?;
    for (offset, argb) in [(0.0, SAMPLE_TOP), (1.0, SAMPLE_BOTTOM)] {
        let color = windows::UI::Color {
            A: (argb >> 24) as u8,
            R: (argb >> 16) as u8,
            G: (argb >> 8) as u8,
            B: argb as u8,
        };
        brush.ColorStops()?.Append(
            &gfx.compositor
                .CreateColorGradientStopWithOffsetAndColor(offset, color)?,
        )?;
    }
    let panel = gfx.compositor.CreateSpriteVisual()?;
    panel.SetBrush(&brush)?;
    panel.SetSize(Vector2 {
        X: width,
        Y: height,
    })?;
    panel.SetClip(&gfx.rounded_clip(width, height, px(layout.button_height / 2.0))?)?;
    visual.Children()?.InsertAtTop(&panel)?;
    // Nothing draws past the gradient's rounded edges.
    visual.SetClip(&gfx.rounded_clip(width, height, px(layout.button_height / 2.0))?)?;
    let mut drawn = Vec::new();
    let Some(look) = look else {
        let sample = gfx.text(&Text {
            text,
            font: Font::Semibold,
            size: layout.body.size * scale,
            line: px(layout.body.line),
            color: color::PRIMARY,
            max_width: width,
            max_lines: 1,
            spacing: 0.0,
        })?;
        let ink = sample.visual.Size()?.X - 2.0 * sample.inset as f32;
        sample.place(
            ((width - ink) / 2.0).round(),
            ((height - px(layout.body.line)) / 2.0).round(),
        )?;
        visual.Children()?.InsertAtTop(&sample.visual)?;
        drawn.push(sample);
        return Ok((visual, drawn));
    };
    // XAML's TextBlock line for a font at this size (about 1.33 of the size: the system fonts' ascent and descent).
    let line = (look.size * 1.33 * scale).ceil();
    let shown = |color| Text {
        text,
        font: Font::System(family(&look.font), 600),
        size: look.size * scale,
        line,
        color,
        // Laid out whole, no ellipsis: XAML's NoWrap TextBlock is cut by its box, not trimmed.
        max_width: 16384.0,
        max_lines: 1,
        spacing: 0.0,
    };
    let main = gfx.text(&shown(look.color))?;
    let ink = main.visual.Size()?.X - 2.0 * main.inset as f32;
    // The box: 7 epx at the sides, 2 above and below (PaintSubtitlePreview's padding).
    let (pad_x, pad_y) = if look.fill.is_some() {
        (px(7.0), px(2.0))
    } else {
        (0.0, 0.0)
    };
    // XAML gives the centred box at most the preview's width: wider text starts at the box's left padding and is cut
    // at its right one.
    let (box_w, box_h) = ((ink + 2.0 * pad_x).min(width), line + 2.0 * pad_y);
    let left = ((width - box_w) / 2.0).round();
    let cue = gfx.compositor.CreateContainerVisual()?;
    cue.SetSize(Vector2 {
        X: width,
        Y: height,
    })?;
    let top = match look.position {
        Position::Top => 0.0,
        Position::LowerThird => height - box_h - px(18.0),
        Position::Bottom => height - box_h - px(7.0),
    };
    if let Some(fill) = look.fill {
        let back = gfx.fill(fill, box_w, box_h)?;
        back.SetOffset(point(left, top))?;
        visual.Children()?.InsertAtTop(&back)?;
    }
    // Above the box.
    visual.Children()?.InsertAtTop(&cue)?;
    cue.SetClip(&gfx.compositor.CreateInsetClipWithInsets(
        left + pad_x,
        0.0,
        width - (left + box_w - pad_x),
        0.0,
    )?)?;
    if let Some(outline) = look.outline {
        let one = px(1.0).max(1.0);
        for (dx, dy) in [(-one, -one), (-one, one), (one, -one), (one, one)] {
            let copy = gfx.text(&shown(outline))?;
            copy.place(left + pad_x + dx, top + pad_y + dy)?;
            cue.Children()?.InsertAtTop(&copy.visual)?;
            drawn.push(copy);
        }
    }
    main.place(left + pad_x, top + pad_y)?;
    cue.Children()?.InsertAtTop(&main.visual)?;
    drawn.push(main);
    Ok((visual, drawn))
}

struct ChoiceScene {
    layer: ContainerVisual,
    _texts: Vec<Drawn>,
    /// The look picker's preview, drawn for the focused option.
    sample: ContainerVisual,
    _sample: Vec<Drawn>,
    list: ContainerVisual,
    clip: ContainerVisual,
    fades: [EdgeFade; 2],
    rows: Vec<(ContainerVisual, Vec<Piece>)>,
    /// Pixels: the panel's top left and size, the list's top in the panel, the visible list height.
    panel: [f32; 4],
    title: [f32; 4],
    hint: [f32; 4],
    list_top: f32,
    list_height: f32,
    /// epx: the list's scroll and its content's height.
    offset: f32,
    extent: f32,
}

impl Drop for SettingsView {
    fn drop(&mut self) {
        if let Err(error) = self.root.Children().and_then(|c| c.RemoveAll()) {
            log::write(&format!("closing settings: {error}"));
        }
    }
}

/// The page's lines, in epx.
struct Frame {
    header_top: f32,
    content_top: f32,
    category_width: f32,
    list_x: f32,
    list_w: f32,
    viewport_top: f32,
    viewport_bottom: f32,
    description_top: f32,
    pitch: f32,
}

impl Frame {
    fn new(l: &Layout, single: bool) -> Self {
        let width = l.content_right - l.content_left;
        let category_width = width / 4.0;
        let (header_top, content_top, list_x, list_w) = if single {
            // ServerListPage: the grid pages' title line and first line; x-accounts' 60 % of the content.
            let lines = crate::grid::GridLines::new(l);
            let list_w = (width * 0.6 * 2.0).round() / 2.0;
            (lines.title_top, lines.first_art, l.content_left, list_w)
        } else {
            let header_top = l.bar_top + l.bar_height + l.gap_l;
            let list_x = l.content_left + category_width + l.gap_l;
            (
                header_top,
                header_top + l.page_title.line + l.gap_l,
                list_x,
                l.content_right - list_x,
            )
        };
        let description_top = l.safe_bottom - DESCRIPTION_LINES as f32 * l.caption.line;
        Self {
            header_top,
            content_top,
            category_width,
            list_x,
            list_w,
            // The pane's S padding above its first line; the list ends S above the description's M gap's end.
            viewport_top: content_top - l.gap_s,
            viewport_bottom: description_top - l.gap_s,
            description_top,
            pitch: l.button_height + l.gap_s,
        }
    }

    fn viewport(&self) -> f32 {
        self.viewport_bottom - self.viewport_top
    }

    fn depth(&self) -> f32 {
        (0.75 * self.pitch).min(self.viewport() / 2.0)
    }
}

impl SettingsView {
    pub fn new(
        compositor: &Compositor,
        root: &ContainerVisual,
        window: (f32, f32),
        fonts: &std::path::Path,
        ui: UiThread,
        events: Arc<dyn Fn(Event) + Send + Sync>,
    ) -> Result<Self> {
        let mut view = Self {
            gfx: Graphics::new(compositor, fonts)?,
            motion: Motion::new(compositor)?,
            ui,
            events,
            content: Content::default(),
            model: Settings::default(),
            active: true,
            root: root.clone(),
            window,
            scene: None,
            offset: 0.0,
            told: None,
            drawn: None,
            rebuilding: false,
            choice: None,
            choice_scene: None,
            accent: None,
        };
        view.build()?;
        Ok(view)
    }

    pub fn input(&mut self, action: Action) -> Result<Move> {
        if let Some(view) = &mut self.accent {
            match view.input(&self.gfx, &self.root, action)? {
                Outcome::Nothing => {}
                Outcome::Focus(name) => self.send(Event::AccentFocus { name }),
                Outcome::Chosen(index) => {
                    self.close_accent()?;
                    self.send(Event::AccentChosen { index });
                }
                Outcome::Custom(index) => {
                    self.close_accent()?;
                    self.send(Event::AccentCustom { index });
                }
                Outcome::Closed => {
                    self.close_accent()?;
                    self.send(Event::AccentClosed);
                }
            }
            return Ok(Move::Nothing);
        }
        if let Some((data, choice)) = &mut self.choice {
            let before = choice.index;
            match choice.apply(action) {
                ChoiceMove::Moved => {
                    let (index, name) = (choice.index, data.options[choice.index].clone());
                    self.redraw_choice_rows(&[before, index], true)?;
                    self.send(Event::ChoiceFocus { index, name });
                }
                ChoiceMove::Chosen(index) => {
                    self.close_choice()?;
                    self.send(Event::Chosen { index });
                }
                ChoiceMove::Closed => {
                    self.close_choice()?;
                    self.send(Event::ChoiceClosed);
                }
                ChoiceMove::Nothing => {}
            }
            return Ok(Move::Nothing);
        }
        let moved = self.model.apply(action);
        match moved {
            Move::Moved => self.refresh(true)?,
            Move::Selected { category, row } => self.send(Event::Select { category, row }),
            Move::SelectedCategory(category) => self.send(Event::SelectCategory { category }),
            _ => {}
        }
        Ok(moved)
    }

    /// The categories and their lines as they are now; focus stays where it was as far as it still exists.
    pub fn set(&mut self, content: Content) -> Result<()> {
        if content == self.content {
            return Ok(());
        }
        let title_changed = content.title != self.content.title
            || content.categories.len() != self.content.categories.len()
            || content.single != self.content.single
            || content.accounts != self.content.accounts;
        // A changed value or description in the list leaves the category column intact.
        if content
            .categories
            .iter()
            .zip(&self.content.categories)
            .any(|(new, old)| new.label != old.label || new.plus != old.plus)
        {
            self.drawn = None;
        }
        self.content = content;
        self.model.set_rows(
            self.content
                .categories
                .iter()
                .map(|c| c.lines.iter().filter(|l| matches!(l, Line::Row(_))).count())
                .collect(),
        );
        self.model.set_single(self.content.single);
        self.model.set_up_leaves(self.content.accounts);
        for (k, category) in self.content.categories.iter().enumerate() {
            if let Some(open) =
                rows(category).position(|r| r.account.as_ref().is_some_and(|a| a.current))
            {
                self.model.entry(k, open);
            }
        }
        if title_changed {
            return self.build();
        }
        if let Some(scene) = &mut self.scene {
            scene.lines_of = usize::MAX;
        }
        self.refresh(false)
    }

    /// Opens the choice panel over the page (the dialog scrim under it), focus on the current value. Focus on the
    /// page stays on its row, where it is again when the panel closes.
    pub fn open_choice(&mut self, data: ChoiceData) -> Result<()> {
        self.close_choice()?;
        if data.options.is_empty() {
            return Ok(());
        }
        let choice = Choice::new(data.options.len(), data.selected);
        let name = data.options[choice.index].clone();
        let index = choice.index;
        self.choice = Some((data, choice));
        self.refresh(false)?;
        self.draw_choice()?;
        self.send(Event::ChoiceFocus { index, name });
        Ok(())
    }

    /// Opens the accent chooser in the list's place (ui-pages.md B.2 item 8 Accent colour), focus on the selected
    /// swatch; the page's row is drawn at rest meanwhile and focus is back on it when the chooser closes.
    pub fn open_accent(&mut self, data: AccentData) -> Result<()> {
        self.close_choice()?;
        self.close_accent()?;
        if data.swatches.is_empty() {
            return Ok(());
        }
        let layout = Layout::new(XBOX);
        let scale = scale_for(self.window, &XBOX);
        let frame = Frame::new(&layout, self.content.single);
        let at = (
            (frame.list_x * scale).round(),
            (frame.content_top * scale).round(),
        );
        let view = AccentView::new(&self.gfx, &self.root, self.window, at, data)?;
        let name = view.focused_name();
        self.accent = Some(view);
        self.show_list(false)?;
        self.refresh(false)?;
        self.send(Event::AccentFocus { name });
        Ok(())
    }

    /// The host's Back: the custom panel closes if it is open, else the chooser; false when neither was open.
    pub fn accent_back(&mut self) -> Result<bool> {
        let Some(view) = &mut self.accent else {
            return Ok(false);
        };
        if view.back(&self.gfx, &self.root)? {
            let name = view.focused_name();
            self.send(Event::AccentFocus { name });
            return Ok(true);
        }
        self.close_accent()
    }

    fn close_accent(&mut self) -> Result<bool> {
        let Some(mut view) = self.accent.take() else {
            return Ok(false);
        };
        view.close(&self.root)?;
        self.show_list(true)?;
        self.refresh(false)?;
        self.told = None;
        self.tell_host();
        Ok(true)
    }

    /// The list and its fades show, or give the chooser their place; the row's description stays on the bottom edge,
    /// as in C#.
    fn show_list(&mut self, shown: bool) -> Result<()> {
        let Some(scene) = &mut self.scene else {
            return Ok(());
        };
        let opacity = if shown { 1.0 } else { 0.0 };
        scene.clip.SetOpacity(opacity)?;
        if shown {
            animate_list(&self.motion, scene, self.offset, false)?;
        } else {
            for fade in &scene.fades {
                fade.visual.SetOpacity(0.0)?;
            }
        }
        Ok(())
    }

    /// Closes the choice panel; false when none was open.
    pub fn close_choice(&mut self) -> Result<bool> {
        let open = self.choice.take().is_some();
        if let Some(scene) = self.choice_scene.take() {
            self.root.Children()?.Remove(&scene.layer)?;
        }
        if open {
            self.refresh(false)?;
            // The page's focus shows again in its own words for Narrator.
            self.told = None;
            self.tell_host();
        }
        Ok(open)
    }

    fn draw_choice(&mut self) -> Result<()> {
        if let Some(scene) = self.choice_scene.take() {
            self.root.Children()?.Remove(&scene.layer)?;
        }
        let Some((data, choice)) = &self.choice else {
            return Ok(());
        };
        let scene = draw_choice(&self.gfx, self.window, data, *choice)?;
        self.root.Children()?.InsertAtTop(&scene.layer)?;
        self.choice_scene = Some(scene);
        self.redraw_choice_rows(&(0..data.options.len()).collect::<Vec<_>>(), false)
    }

    /// Draws options `which` again (focused or not) and keeps the focused one in view.
    fn redraw_choice_rows(&mut self, which: &[usize], animate: bool) -> Result<()> {
        let (Some((data, choice)), Some(scene)) = (&self.choice, &mut self.choice_scene) else {
            return Ok(());
        };
        let layout = Layout::new(XBOX);
        let scale = scale_for(self.window, &XBOX);
        let px = |epx: f32| (epx * scale).round();
        let width = px(layout.settings_choice_panel_width)
            - 2.0 * px(layout.dialog_padding)
            - 2.0 * px(layout.focus_reach);
        let accent = self.gfx.accent.get();
        for &index in which {
            let Some((visual, drawn)) = scene.rows.get_mut(index) else {
                continue;
            };
            let focused = index == choice.index;
            let (fill, ink) = if focused {
                (color::FILL_FOCUSED, color::FILL_FOCUSED_TEXT)
            } else {
                (0, color::PRIMARY)
            };
            let font = if focused {
                Font::Semibold
            } else {
                Font::Regular
            };
            let (row, mut texts) = surface(
                &self.gfx,
                &layout,
                scale,
                width,
                fill,
                focused,
                // The check's column (OptionPanel: an auto column S after the label) while it shows.
                if data.selected == Some(index) {
                    px(layout.top_bar_icon) + px(layout.gap_s)
                } else {
                    0.0
                },
                &[(data.options[index].as_str(), font, ink, false)],
            )?;
            if data.selected == Some(index) {
                let side = px(layout.top_bar_icon);
                let check = self
                    .gfx
                    .icon(Icon::Check, side, if focused { ink } else { accent })?;
                check.place(
                    width - px(layout.gap_m) - side,
                    ((px(layout.button_height) - side) / 2.0).round(),
                )?;
                row.Children()?.InsertAtTop(&check.visual)?;
                texts.push(Piece {
                    drawn: check,
                    letters: None,
                });
            }
            let children = visual.Children()?;
            children.RemoveAll()?;
            children.InsertAtTop(&row)?;
            *drawn = texts;
        }
        if let Some(look) = data.previews.get(choice.index) {
            let inner = px(layout.settings_choice_panel_width) - 2.0 * px(layout.dialog_padding);
            let (panel, drawn) =
                draw_sample(&self.gfx, &layout, scale, inner, &data.sample, Some(look))?;
            let children = scene.sample.Children()?;
            children.RemoveAll()?;
            children.InsertAtTop(&panel)?;
            scene._sample = drawn;
        }
        let pitch = layout.button_height + layout.gap_s;
        let target = scroll_to(
            (
                layout.gap_s + choice.index as f32 * pitch,
                layout.button_height,
            ),
            layout.focus_reach,
            (scene.list_height / scale, scene.extent),
            pitch,
            scene.offset,
        );
        if target != scene.offset || !animate {
            scene.offset = target;
            let pad = px(layout.dialog_padding);
            let y = scene.list_top - px(target);
            if animate {
                self.motion
                    .slide_y(&scene.list.cast::<Visual>()?, y, timing::SCROLL)?;
            } else {
                scene.list.SetOffset(point(pad, y))?;
            }
        }
        // Faded where there is more beyond an edge, clipped a fade's depth further there (the rows list's rule).
        let max = (scene.extent - scene.list_height / scale).max(0.0);
        let (top, bottom) = (max > 0.0 && scene.offset > 0.0, scene.offset < max - 0.01);
        let depth = scene.fades[0].visual.Size()?.Y;
        let height = scene.panel[3];
        let inset_top = scene.list_top + if top { depth } else { 0.0 };
        let inset_bottom =
            height - scene.list_top - scene.list_height + if bottom { depth } else { 0.0 };
        scene
            .clip
            .SetClip(&self.gfx.compositor.CreateInsetClipWithInsets(
                0.0,
                inset_top,
                0.0,
                inset_bottom.max(0.0),
            )?)?;
        scene.fades[0]
            .visual
            .SetOpacity(if top { 1.0 } else { 0.0 })?;
        scene.fades[1]
            .visual
            .SetOpacity(if bottom { 1.0 } else { 0.0 })?;
        Ok(())
    }

    /// Focus on a category (`row` None) or a row of it, without a slide (a closed panel, a return).
    pub fn focus(&mut self, category: usize, row: Option<usize>) -> Result<()> {
        if self.model.focus(category, row) {
            self.refresh(false)?;
        }
        Ok(())
    }

    pub fn set_active(&mut self, active: bool) -> Result<()> {
        if active != self.active {
            self.active = active;
            self.refresh(false)?;
        }
        Ok(())
    }

    pub fn resize(&mut self, window: (f32, f32)) -> Result<()> {
        if window != self.window {
            self.window = window;
            self.build()?;
        }
        Ok(())
    }

    pub fn set_accent(&mut self, argb: u32) -> Result<()> {
        // Nothing here uses the accent yet; kept for the next ones (the accent chooser).
        let _ = self.gfx.accent.set(argb);
        Ok(())
    }

    pub fn check_device(&mut self) {
        self.recover();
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

    pub fn rebuild(&mut self) -> Result<()> {
        self.rebuilding = false;
        self.root.Children()?.RemoveAll()?;
        self.scene = None;
        self.gfx.recreate_device()?;
        self.build()
    }

    pub fn place(&self) -> Where {
        Where {
            category: self.model.category(),
            row: self.model.row(),
            offset: self.offset,
            lines: self.scene.as_ref().map_or(0, |s| s.lines.len()),
        }
    }

    fn recover(&mut self) {
        if !self.rebuilding && self.gfx.is_lost() {
            log::write("graphics device lost: rebuilding settings");
            self.rebuilding = true;
            self.ui.post_idle(|| {
                with("rebuild", SettingsView::rebuild);
            });
        }
    }

    fn send(&self, event: Event) {
        let events = self.events.clone();
        self.ui.post(move || events(event));
    }

    fn build(&mut self) -> Result<()> {
        self.root.Children()?.RemoveAll()?;
        self.scene = None;
        let layout = Layout::new(XBOX);
        let scale = scale_for(self.window, &XBOX);
        let px = |epx: f32| (epx * scale).round();
        let frame = Frame::new(&layout, self.content.single);
        let compositor = self.gfx.compositor.clone();
        let root = self.root.Children()?;
        let title = self.gfx.text(&Text {
            text: &self.content.title,
            font: Font::Bold,
            size: layout.page_title.size * scale,
            line: px(layout.page_title.line),
            color: color::PRIMARY,
            max_width: px(layout.content_right - layout.content_left),
            max_lines: 1,
            spacing: 0.0,
        })?;
        title.place(px(layout.content_left), px(frame.header_top))?;
        root.InsertAtTop(&title.visual)?;
        let title_rect = title.rect()?;
        let categories = compositor.CreateContainerVisual()?;
        root.InsertAtTop(&categories)?;

        // The list: drawn directly inside the opaque part, and through the fades' pictures at its edges.
        let (width, height) = self.window;
        let clip = compositor.CreateContainerVisual()?;
        clip.SetSize(Vector2 {
            X: width,
            Y: height,
        })?;
        let host = compositor.CreateContainerVisual()?;
        let list = compositor.CreateContainerVisual()?;
        host.Children()?.InsertAtTop(&list)?;
        clip.Children()?.InsertAtTop(&host)?;
        root.InsertAtTop(&clip)?;
        let left = px(frame.list_x - layout.focus_reach);
        let band = Vector2 {
            X: px(frame.list_x + frame.list_w + layout.focus_reach) - left,
            Y: px(frame.depth()),
        };
        let top = self.gfx.edge_fade(
            &host.cast()?,
            point(left, px(frame.viewport_top)),
            band,
            Fade::Down,
        )?;
        let bottom = self.gfx.edge_fade(
            &host.cast()?,
            point(left, px(frame.viewport_bottom) - band.Y),
            band,
            Fade::Up,
        )?;
        for fade in [&top, &bottom] {
            fade.visual.SetOpacity(0.0)?;
            root.InsertAtTop(&fade.visual)?;
        }
        let description = compositor.CreateContainerVisual()?;
        root.InsertAtTop(&description)?;
        self.scene = Some(Scene {
            layout,
            category_icons: Vec::new(),
            single: self.content.single,
            scale,
            _title: title,
            title_rect,
            categories,
            category_views: Vec::new(),
            clip,
            list,
            lines: Vec::new(),
            lines_of: usize::MAX,
            extent: 0.0,
            fades: [top, bottom],
            description,
            _description: None,
            description_rect: None,
        });
        self.drawn = None;
        self.refresh(false)?;
        self.draw_choice()?;
        if let Some(view) = &mut self.accent {
            let at = (px(frame.list_x), px(frame.content_top));
            view.attach(&self.gfx, &self.root, self.window, at)?;
            self.show_list(false)?;
        }
        Ok(())
    }

    /// Draws what changed since the last call (categories, lines, focus) and moves the list.
    fn refresh(&mut self, animate: bool) -> Result<()> {
        let category = self.model.category();
        let row = self.model.row();
        // One focus (PM-Settings-2): while a choice panel is open the page draws its row at rest, under the scrim.
        let panel = self
            .choice
            .as_ref()
            .map(|(_, choice)| choice.index)
            .or(self.accent.as_ref().map(|_| 0));
        let active = matches!(
            self.model.shown(self.active, panel),
            Some(Shown::Category(_) | Shown::Row { .. })
        );
        let now = (category, row, active);
        let Some(scene) = &mut self.scene else {
            return Ok(());
        };
        let new_lines = scene.lines_of != category;
        if self.drawn != Some(now) || new_lines {
            let before = self.drawn.replace(now);
            let column = |(index, row, active): (usize, Option<usize>, bool)| {
                (index, active && row.is_none())
            };
            if before.map(column) != Some(column(now)) {
                draw_categories(&self.gfx, &self.content, scene, column(now))?;
            }
            let focused = row.filter(|_| active);
            if new_lines {
                draw_lines(&self.gfx, &self.content, scene, category, focused)?;
                self.offset = 0.0;
                animate_list(&self.motion, scene, 0.0, false)?;
            } else {
                let was = before.and_then(|b| b.1.filter(|_| b.2));
                for at in [was, focused].into_iter().flatten() {
                    redraw_row(
                        &self.gfx,
                        &self.content,
                        scene,
                        category,
                        at,
                        focused == Some(at),
                    )?;
                }
            }
            draw_description(&self.gfx, &self.content, scene, category, row)?;
        }
        // The list follows the focused row.
        if let Some(r) = row
            && let Some(line) = scene.lines.iter().find(|l| l.row == Some(r))
        {
            let frame = Frame::new(&scene.layout, scene.single);
            let target = scroll_to(
                // In the pane, under its S padding (SettingsViewportInsetsV2).
                (scene.layout.gap_s + line.top, line.height),
                scene.layout.focus_reach,
                (frame.viewport(), scene.extent),
                frame.pitch,
                self.offset,
            );
            if target != self.offset {
                self.offset = target;
                animate_list(&self.motion, scene, target, animate)?;
            }
        }
        self.tell_host();
        Ok(())
    }

    fn tell_host(&mut self) {
        if self.choice.is_some() || self.accent.is_some() {
            return;
        }
        let now = (self.model.category(), self.model.row());
        if self.told == Some(now) {
            return;
        }
        // In the page's stats log: each place reported, and the one before (a report nobody asked for shows here).
        log::write(&format!(
            "settings focus told {now:?} after {:?}",
            self.told
        ));
        self.told = Some(now);
        let Some(category) = self.content.categories.get(now.0) else {
            return;
        };
        match now.1 {
            None => self.send(Event::CategoryFocus {
                index: now.0,
                name: category.label.clone(),
            }),
            Some(row) => {
                let name = rows(category)
                    .nth(row)
                    .map(|r| {
                        if r.value.is_empty() {
                            r.label.clone()
                        } else {
                            format!("{}, {}", r.label, r.value)
                        }
                    })
                    .unwrap_or_default();
                self.send(Event::RowFocus {
                    category: now.0,
                    row,
                    name,
                });
            }
        }
    }

    /// The page at rest as a Trueline screen (Trueline's README, "A screen"), in epx.
    pub fn trueline(&self) -> Option<String> {
        let scene = self.scene.as_ref()?;
        let (layout, scale) = (&scene.layout, scene.scale);
        let size = (self.window.0 / scale, self.window.1 / scale);
        let frame = Frame::new(layout, scene.single);
        let mut screen = Screen::new("Rust settings", layout, size, false);
        let at = |px: [f32; 4], dy: f32| Rect::from_px(px, scale, (0.0, dy));
        screen.push(
            Part::new("title", "text", "page title", at(scene.title_rect, 0.0))
                .with("edge", "left")
                .with("ink", true),
        );
        for (k, (visual, drawn)) in scene.category_views.iter().enumerate() {
            let Some(category) = self.content.categories.get(k) else {
                continue;
            };
            let Ok(offset) = visual.Offset() else {
                continue;
            };
            let id = format!("category{k}");
            let pill = [
                offset.X,
                offset.Y,
                (frame.category_width * scale).round(),
                (layout.button_height * scale).round(),
            ];
            screen.push(
                Part::new(&id, "button", category.label.as_str(), at(pill, 0.0))
                    .with("edge", "left")
                    .with("spaced", "categories"),
            );
            if let Some(piece) = drawn.first()
                && let Ok(r) = piece.drawn.rect()
            {
                let shift = |b: [f32; 4]| at([offset.X + b[0], offset.Y + b[1], b[2], b[3]], 0.0);
                let mut part = Part::new(format!("{id}-label"), "text", "category label", shift(r))
                    .with("in", id.as_str())
                    .with("centre", "y")
                    .with("ink", true);
                if let Some((capital, low)) = piece.letters {
                    part = part.with("capital", shift(capital)).with("low", shift(low));
                }
                screen.push(part);
            }
        }
        let list_top = frame.viewport_top + layout.gap_s - self.offset;
        for (k, line) in scene.lines.iter().enumerate() {
            let y = list_top + line.top;
            // Only what shows whole between the list's edges.
            if y < frame.viewport_top || y + line.height > frame.viewport_bottom {
                continue;
            }
            let id = format!("line{k}");
            for (n, (kind, name, px, letters)) in line.marks.iter().enumerate() {
                let mut part = Part::new(
                    if n == 0 {
                        id.clone()
                    } else {
                        format!("{id}-{n}")
                    },
                    kind,
                    *name,
                    at(*px, y),
                );
                if n > 0 {
                    // A row's label, value and › are centred on its plate from top to bottom.
                    part = part.with("in", id.as_str());
                    if line.row.is_some() {
                        part = part.with("centre", "y");
                    }
                }
                if *kind == "text" {
                    part = part.with("ink", true);
                }
                if let Some((capital, low)) = letters {
                    part = part
                        .with("capital", at(*capital, y))
                        .with("low", at(*low, y));
                }
                screen.push(part);
            }
        }
        // The rows' column (ui-pages.md B.2 item 8: the list and the description under it share it).
        screen.push(Part::new(
            "column",
            "box",
            "rows column",
            Rect::new(
                frame.list_x,
                frame.viewport_top,
                frame.list_w,
                layout.safe_bottom - frame.viewport_top,
            ),
        ));
        if let Some(px) = scene.description_rect {
            screen.push(
                Part::new("description", "text", "description", at(px, 0.0))
                    .with("in", "column")
                    .with("flush", true)
                    .with("ink", true),
            );
        }
        if let Some(accent) = &self.accent {
            accent.trueline(&mut screen, scale);
        }
        if let Some(choice) = &self.choice_scene {
            let [x, y, w, h] = choice.panel;
            let at =
                |r: [f32; 4]| Rect::from_px([x + r[0], y + r[1], r[2], r[3]], scale, (0.0, 0.0));
            screen.push(
                Part::new("choice", "panel", "choice panel", at([0.0, 0.0, w, h]))
                    .with("centre", "x"),
            );
            screen.push(
                Part::new("choice-title", "text", "choice title", at(choice.title))
                    .with("in", "choice")
                    .with("flush", true)
                    .with("ink", true),
            );
            screen.push(
                Part::new("choice-hint", "text", "choice hint", at(choice.hint))
                    .with("in", "choice")
                    .with("ink", true),
            );
            let pad = (layout.dialog_padding * scale).round();
            let reach = (layout.focus_reach * scale).round();
            let pitch = ((layout.button_height + layout.gap_s) * scale).round();
            let bh = (layout.button_height * scale).round();
            for (k, (_, drawn)) in choice.rows.iter().enumerate() {
                let top = choice.list_top + (layout.gap_s * scale).round() + k as f32 * pitch
                    - (choice.offset * scale).round();
                if top < choice.list_top || top + bh > choice.list_top + choice.list_height {
                    continue;
                }
                let id = format!("option{k}");
                let row_w = w - 2.0 * pad - 2.0 * reach;
                screen.push(
                    Part::new(&id, "button", "option", at([pad + reach, top, row_w, bh]))
                        .with("in", "choice"),
                );
                if let Some(piece) = drawn.first()
                    && let Ok(r) = piece.drawn.rect()
                {
                    let shift = |b: [f32; 4]| at([pad + reach + b[0], top + b[1], b[2], b[3]]);
                    let mut part =
                        Part::new(format!("{id}-label"), "text", "option label", shift(r))
                            .with("in", id.as_str())
                            .with("centre", "y")
                            .with("ink", true);
                    if let Some((capital, low)) = piece.letters {
                        part = part.with("capital", shift(capital)).with("low", shift(low));
                    }
                    screen.push(part);
                }
            }
        }
        Some(screen.to_json())
    }
}

/// The choice panel (OptionPanel's look): the dialog scrim over the page, the dialog surface centred, its bold title, the
/// hint under it, and the options a button high, S apart, in a list at most as high as a dialog's inner height allows.
fn draw_choice(
    gfx: &Graphics,
    window: (f32, f32),
    data: &ChoiceData,
    choice: Choice,
) -> Result<ChoiceScene> {
    let layout = Layout::new(XBOX);
    let scale = scale_for(window, &XBOX);
    let px = |epx: f32| (epx * scale).round();
    let compositor = &gfx.compositor;
    let layer = compositor.CreateContainerVisual()?;
    layer.SetSize(Vector2 {
        X: window.0,
        Y: window.1,
    })?;
    layer.Children()?.InsertAtTop(&gfx.fill(
        color::with_alpha(0xFF00_0000, DIALOG_SCRIM),
        window.0,
        window.1,
    )?)?;
    let (pad, width) = (
        px(layout.dialog_padding),
        px(layout.settings_choice_panel_width),
    );
    let inner = width - 2.0 * pad;
    let count = data.options.len() as f32;
    let extent = layout.gap_s
        + count * layout.button_height
        + (count - 1.0).max(0.0) * layout.gap_s
        + layout.gap_s;
    let most = layout.dialog_inner_max_height
        - layout.dialog_title.line
        - layout.caption.line
        - layout.gap_m
        // OptionPanel: the preview and its M under it come out of the list's room.
        - if data.previews.is_empty() { 0.0 } else { 2.0 * layout.button_height + layout.gap_m };
    let list_height = px(extent.min(most));
    let hint_top = pad + px(layout.dialog_title.line) + px(layout.gap_s);
    let sample_top = hint_top + px(layout.caption.line) + px(layout.gap_m);
    let list_top = if data.previews.is_empty() {
        sample_top
    } else {
        sample_top + px(2.0 * layout.button_height) + px(layout.gap_m)
    };
    let height = list_top + list_height + pad;
    let (x, y) = (
        ((window.0 - width) / 2.0).round(),
        ((window.1 - height) / 2.0).round(),
    );
    let panel = compositor.CreateContainerVisual()?;
    panel.SetOffset(point(x, y))?;
    panel.SetSize(Vector2 {
        X: width,
        Y: height,
    })?;
    let surface = gfx.fill(DIALOG_SURFACE, width, height)?;
    surface.SetClip(&gfx.rounded_clip(width, height, px(layout.dialog_radius))?)?;
    panel.Children()?.InsertAtTop(&surface)?;
    let title = gfx.text(&Text {
        text: &data.title,
        font: Font::Bold,
        size: layout.dialog_title.size * scale,
        line: px(layout.dialog_title.line),
        color: color::PRIMARY,
        max_width: inner,
        max_lines: 1,
        spacing: 0.0,
    })?;
    title.place(pad, pad)?;
    let hint = gfx.text(&Text {
        text: &data.hint,
        font: Font::Regular,
        size: layout.caption.size * scale,
        line: px(layout.caption.line),
        color: TERTIARY,
        max_width: inner,
        max_lines: 1,
        spacing: 0.0,
    })?;
    hint.place(pad, hint_top)?;
    panel.Children()?.InsertAtTop(&title.visual)?;
    panel.Children()?.InsertAtTop(&hint.visual)?;
    let sample = compositor.CreateContainerVisual()?;
    sample.SetOffset(point(pad, sample_top))?;
    panel.Children()?.InsertAtTop(&sample)?;
    let clip = compositor.CreateContainerVisual()?;
    // As the page's list: the clip spans the panel, its insets the list's band (and a fade's depth more where one
    // shows); the fades draw the host's picture at the band's edges. The rings reach past the options, inside the band.
    clip.SetSize(Vector2 {
        X: width,
        Y: height,
    })?;
    let host = compositor.CreateContainerVisual()?;
    let list = compositor.CreateContainerVisual()?;
    list.SetOffset(point(pad, list_top))?;
    host.Children()?.InsertAtTop(&list)?;
    clip.Children()?.InsertAtTop(&host)?;
    panel.Children()?.InsertAtTop(&clip)?;
    let pitch = layout.button_height + layout.gap_s;
    let band = Vector2 {
        X: inner,
        Y: px((0.75 * pitch).min(extent.min(most) / 2.0)),
    };
    let top = gfx.edge_fade(&host.cast()?, point(pad, list_top), band, Fade::Down)?;
    let bottom = gfx.edge_fade(
        &host.cast()?,
        point(pad, list_top + list_height - band.Y),
        band,
        Fade::Up,
    )?;
    for fade in [&top, &bottom] {
        fade.visual.SetOpacity(0.0)?;
        panel.Children()?.InsertAtTop(&fade.visual)?;
    }
    let mut rows = Vec::new();
    for k in 0..data.options.len() {
        let row = compositor.CreateContainerVisual()?;
        row.SetOffset(point(
            px(layout.focus_reach),
            px(layout.gap_s) + k as f32 * px(layout.button_height + layout.gap_s),
        ))?;
        list.Children()?.InsertAtTop(&row)?;
        rows.push((row, Vec::new()));
    }
    layer.Children()?.InsertAtTop(&panel)?;
    let (title_rect, hint_rect) = (title.rect()?, hint.rect()?);
    let _ = choice;
    Ok(ChoiceScene {
        layer,
        _texts: vec![title, hint],
        sample,
        _sample: Vec::new(),
        list,
        clip,
        fades: [top, bottom],
        rows,
        panel: [x, y, width, height],
        title: title_rect,
        hint: hint_rect,
        list_top,
        list_height,
        offset: 0.0,
        extent,
    })
}

fn rows(category: &Category) -> impl Iterator<Item = &Row> {
    category.lines.iter().filter_map(|line| match line {
        Line::Row(row) => Some(row),
        _ => None,
    })
}

/// Slides (or puts) the list to `offset` and shows the fades where there is more beyond an edge.
fn animate_list(motion: &Motion, scene: &mut Scene, offset: f32, animate: bool) -> Result<()> {
    let layout = scene.layout;
    let px = |epx: f32| (epx * scene.scale).round();
    let frame = Frame::new(&layout, scene.single);
    let y = px(frame.viewport_top + layout.gap_s - offset);
    if animate {
        motion.slide_y(&scene.list.cast::<Visual>()?, y, timing::SCROLL)?;
    } else {
        scene.list.SetOffset(point(0.0, y))?;
    }
    let max = (scene.extent - frame.viewport()).max(0.0);
    let (top, bottom) = (max > 0.0 && offset > 0.0, offset < max);
    let depth = px(frame.depth());
    let height = scene.clip.Size()?.Y;
    let inset_top = px(frame.viewport_top) + if top { depth } else { 0.0 };
    let inset_bottom = height - px(frame.viewport_bottom) + if bottom { depth } else { 0.0 };
    scene
        .clip
        .SetClip(&scene.clip.Compositor()?.CreateInsetClipWithInsets(
            0.0,
            inset_top,
            0.0,
            inset_bottom.max(0.0),
        )?)?;
    scene.fades[0]
        .visual
        .SetOpacity(if top { 1.0 } else { 0.0 })?;
    scene.fades[1]
        .visual
        .SetOpacity(if bottom { 1.0 } else { 0.0 })?;
    Ok(())
}

/// The category column: each a button high, S apart; the focused one white, the selected one white 14 % with its
/// label bright and semibold, the others tertiary.
fn draw_categories(
    gfx: &Graphics,
    content: &Content,
    scene: &mut Scene,
    (category, column_focused): (usize, bool),
) -> Result<()> {
    let layout = scene.layout;
    let scale = scene.scale;
    let px = |epx: f32| (epx * scale).round();
    let frame = Frame::new(&layout, scene.single);
    let children = scene.categories.Children()?;
    children.RemoveAll()?;
    scene.category_views.clear();
    scene.category_icons.clear();
    if scene.single {
        return Ok(());
    }
    for (k, data) in content.categories.iter().enumerate() {
        let focused = column_focused && k == category;
        let selected = k == category;
        let (fill, ink) = if focused {
            (color::FILL_FOCUSED, color::FILL_FOCUSED_TEXT)
        } else if selected {
            (
                color::with_alpha(color::PRIMARY, SELECTED_FILL),
                color::PRIMARY,
            )
        } else {
            (0, TERTIARY)
        };
        let (visual, drawn) = surface(
            gfx,
            &layout,
            scale,
            px(frame.category_width),
            fill,
            focused,
            0.0,
            &[(
                &data.label,
                if selected {
                    Font::Semibold
                } else {
                    Font::Regular
                },
                ink,
                false,
            )],
        )?;
        visual.SetOffset(point(
            px(layout.content_left),
            px(frame.content_top + k as f32 * (layout.button_height + layout.gap_s)),
        ))?;
        if data.plus {
            // ChangeAccountPage.RailRow: the plus (rest tertiary, focused ink), S before the label.
            let side = px(layout.field_icon);
            let pad = px(layout.gap_m);
            let height = visual.Size()?.Y;
            let plus = gfx.icon(Icon::Plus, side, ink)?;
            plus.place(pad, ((height - side) / 2.0).round())?;
            visual.Children()?.InsertAtTop(&plus.visual)?;
            if let Some(piece) = drawn.first() {
                let at = piece.drawn.visual.Offset()?;
                piece
                    .drawn
                    .visual
                    .SetOffset(point(at.X + side + px(layout.gap_s), at.Y))?;
            }
            scene.category_icons.push(plus);
        }
        children.InsertAtTop(&visual)?;
        scene.category_views.push((visual, drawn));
    }
    Ok(())
}

/// A text drawn on a surface, and its first capital's and first plain small letter's boxes (Trueline's `capital` and
/// `low`, pixels in the surface) when it has both.
struct Piece {
    drawn: Drawn,
    letters: Option<([f32; 4], [f32; 4])>,
}

/// A button-high surface `width` pixels wide with M padding: `texts` from the left, a `true` one right-aligned after
/// the others (a value, the ›), `reserve` pixels kept free at the right (the choice panel's check). The texts sit
/// raised by the label lift, as LayoutV2 buttons' labels. Returns its visual and the texts in `texts`' order.
#[allow(clippy::too_many_arguments)]
fn surface(
    gfx: &Graphics,
    layout: &Layout,
    scale: f32,
    width: f32,
    fill: u32,
    ring: bool,
    reserve: f32,
    texts: &[(&str, Font, u32, bool)],
) -> Result<(ContainerVisual, Vec<Piece>)> {
    let px = |epx: f32| (epx * scale).round();
    let height = px(layout.button_height);
    let visual = gfx.compositor.CreateContainerVisual()?;
    visual.SetSize(Vector2 {
        X: width,
        Y: height,
    })?;
    if fill >> 24 != 0 {
        let shape = gfx.fill(fill, width, height)?;
        shape.SetClip(&gfx.rounded_clip(width, height, px(layout.button_height / 2.0))?)?;
        visual.Children()?.InsertAtTop(&shape)?;
    }
    if ring {
        // The focus visual (ui-tokens focus ring): a line, a reach away from the plate, the gap left dark.
        let reach = px(layout.focus_reach);
        let outline = gfx.outline(
            width + 2.0 * reach,
            height + 2.0 * reach,
            px(layout.button_height / 2.0) + reach,
            px(layout.focus_line),
        )?;
        outline.SetOffset(point(-reach, -reach))?;
        visual.Children()?.InsertAtTop(&outline)?;
    }
    let pad = px(layout.gap_m);
    let line = px(layout.body.line);
    let y = ((height - line) / 2.0).round() - px(layout.label_lift);
    fn style<'a>(
        layout: &Layout,
        scale: f32,
        line: f32,
        text: &'a str,
        font: Font,
        ink: u32,
        max_width: f32,
    ) -> Text<'a> {
        Text {
            text,
            font,
            size: layout.body.size * scale,
            line,
            color: ink,
            max_width: max_width.max(1.0),
            max_lines: 1,
            spacing: 0.0,
        }
    }
    let mut parts: Vec<Option<Piece>> = texts.iter().map(|_| None).collect();
    let mut place = |k: usize, text: Text, x: f32, drawn: Drawn| -> Result<()> {
        drawn.place(x, y)?;
        visual.Children()?.InsertAtTop(&drawn.visual)?;
        let letters = match crate::trueline::capital_and_low(text.text) {
            Some((capital, low)) => {
                let r = drawn.rect()?;
                let letter = |index| -> Result<[f32; 4]> {
                    let b = gfx.letter_box(&text, index)?;
                    Ok([r[0] + b[0], r[1] + b[1], b[2], b[3]])
                };
                Some((letter(capital)?, letter(low)?))
            }
            None => None,
        };
        parts[k] = Some(Piece { drawn, letters });
        Ok(())
    };
    // Right-aligned parts first, from the right edge; the label gets what they leave.
    let mut right = width - pad - reserve;
    for (k, &(text, font, ink, _)) in texts.iter().enumerate().filter(|t| t.1.3).rev() {
        let shown = style(layout, scale, line, text, font, ink, right - pad);
        let drawn = gfx.text(&shown)?;
        let ink_width = drawn.visual.Size()?.X - 2.0 * drawn.inset as f32;
        right -= ink_width;
        place(k, shown, right, drawn)?;
        right -= px(layout.gap_s);
    }
    for (k, &(text, font, ink, _)) in texts.iter().enumerate().filter(|t| !t.1.3) {
        let shown = style(
            layout,
            scale,
            line,
            text,
            font,
            ink,
            right - pad - px(layout.gap_s),
        );
        let drawn = gfx.text(&shown)?;
        place(k, shown, pad, drawn)?;
    }
    Ok((visual, parts.into_iter().flatten().collect()))
}

/// The category's lines, top to bottom: headers (caption, tertiary, upper case, M in, S above and below), rows (a
/// button high, S under), results (caption, secondary, wrapping, M in, S under) and the sample panel.
fn draw_lines(
    gfx: &Graphics,
    content: &Content,
    scene: &mut Scene,
    category: usize,
    focused: Option<usize>,
) -> Result<()> {
    let layout = scene.layout;
    let scale = scene.scale;
    let px = |epx: f32| (epx * scale).round();
    let frame = Frame::new(&layout, scene.single);
    let children = scene.list.Children()?;
    children.RemoveAll()?;
    scene.lines.clear();
    scene.lines_of = category;
    let Some(data) = content.categories.get(category) else {
        scene.extent = 0.0;
        return Ok(());
    };
    let mut y = 0.0;
    let mut row = 0;
    let x = px(frame.list_x);
    let width = px(frame.list_w);
    for line in &data.lines {
        let visual = gfx.compositor.CreateContainerVisual()?;
        let (drawn, height, gap, marks, number) = match line {
            Line::Header(text) => {
                let upper = text.to_uppercase();
                let header = caption(
                    gfx,
                    &layout,
                    scale,
                    &upper,
                    TERTIARY,
                    width - px(layout.gap_m),
                )?;
                header.place(px(layout.gap_m), px(layout.gap_s))?;
                visual.Children()?.InsertAtTop(&header.visual)?;
                let rect = header.rect()?;
                (
                    vec![header],
                    layout.gap_s + layout.caption.line,
                    layout.gap_s,
                    vec![("text", "group header", rect, None)],
                    None,
                )
            }
            Line::Row(data) => {
                row += 1;
                (
                    Vec::new(),
                    if data.account.is_some() {
                        layout.account_row_height
                    } else {
                        layout.button_height
                    },
                    layout.gap_s,
                    Vec::new(),
                    Some(row - 1),
                )
            }
            Line::Result(text) => {
                let result = gfx.text(&Text {
                    text,
                    font: Font::Regular,
                    size: layout.caption.size * scale,
                    line: px(layout.caption.line),
                    color: color::SECONDARY,
                    max_width: width - px(layout.gap_m),
                    max_lines: 8,
                    spacing: 0.0,
                })?;
                result.place(px(layout.gap_m), 0.0)?;
                visual.Children()?.InsertAtTop(&result.visual)?;
                let rect = result.rect()?;
                let lines = (rect[3] / px(layout.caption.line)).round().max(1.0);
                (
                    vec![result],
                    lines * layout.caption.line,
                    layout.gap_s,
                    vec![("text", "result", rect, None)],
                    None,
                )
            }
            Line::Sample(text, look) => {
                let height = 2.0 * layout.button_height;
                let (panel, drawn) = draw_sample(gfx, &layout, scale, width, text, look.as_ref())?;
                visual.Children()?.InsertAtTop(&panel)?;
                (
                    drawn,
                    height,
                    layout.gap_s,
                    vec![("panel", "sample", [0.0, 0.0, width, px(height)], None)],
                    None,
                )
            }
        };
        visual.SetOffset(point(x, px(y)))?;
        children.InsertAtTop(&visual)?;
        let marks = marks
            .into_iter()
            .map(|(k, n, r, l)| (k, n, [r[0] + x, r[1], r[2], r[3]], l))
            .collect();
        scene.lines.push(LineView {
            visual,
            _drawn: drawn,
            top: y,
            height,
            row: number,
            marks,
        });
        y += height + gap;
    }
    // The pane's S padding above and below its lines.
    scene.extent = layout.gap_s + y + layout.gap_s;
    for at in 0..scene.lines.len() {
        if let Some(r) = scene.lines[at].row {
            redraw_row(gfx, content, scene, category, r, focused == Some(r))?;
        }
    }
    Ok(())
}

fn caption(
    gfx: &Graphics,
    layout: &Layout,
    scale: f32,
    text: &str,
    ink: u32,
    width: f32,
) -> Result<Drawn> {
    gfx.text(&Text {
        text,
        font: Font::Regular,
        size: layout.caption.size * scale,
        line: (layout.caption.line * scale).round(),
        color: ink,
        max_width: width.max(1.0),
        max_lines: 1,
        spacing: 0.0,
    })
}

/// Draws row `row` of the category again, focused or at rest.
fn redraw_row(
    gfx: &Graphics,
    content: &Content,
    scene: &mut Scene,
    category: usize,
    row: usize,
    focused: bool,
) -> Result<()> {
    let Some(data) = content
        .categories
        .get(category)
        .and_then(|c| rows(c).nth(row))
    else {
        return Ok(());
    };
    let layout = scene.layout;
    let scale = scene.scale;
    let width = (Frame::new(&layout, scene.single).list_w * scale).round();
    if let Some(account) = &data.account {
        let all = content
            .categories
            .get(category)
            .map(|c| rows(c).collect::<Vec<_>>())
            .unwrap_or_default();
        let width = account_width(gfx, &layout, scale, &all, width)?;
        let x = (Frame::new(&layout, scene.single).list_x * scale).round();
        let Some(line) = scene.lines.iter_mut().find(|l| l.row == Some(row)) else {
            return Ok(());
        };
        let (visual, drawn, name) =
            account_row(gfx, &layout, scale, width, data, account, focused)?;
        let children = line.visual.Children()?;
        children.RemoveAll()?;
        children.InsertAtTop(&visual)?;
        let shift = |b: [f32; 4]| [b[0] + x, b[1], b[2], b[3]];
        line.marks = vec![
            (
                "button",
                "account row",
                [x, 0.0, width, visual.Size()?.Y],
                None,
            ),
            ("text", "label", shift(name), None),
        ];
        line._drawn = drawn;
        return Ok(());
    }
    let Some(line) = scene.lines.iter_mut().find(|l| l.row == Some(row)) else {
        return Ok(());
    };
    let ink = if focused {
        color::FILL_FOCUSED_TEXT
    } else {
        color::PRIMARY
    };
    let label_ink = match (data.destructive, focused) {
        (true, true) => DESTRUCTIVE_ON_LIGHT,
        (true, false) => DESTRUCTIVE_ON_DARK,
        (false, _) => ink,
    };
    let quiet = if focused {
        color::FILL_FOCUSED_TEXT
    } else {
        color::QUATERNARY
    };
    let mut texts = vec![(
        data.label.as_str(),
        if focused {
            Font::Semibold
        } else {
            Font::Medium
        },
        label_ink,
        false,
    )];
    if !data.value.is_empty() {
        texts.push((data.value.as_str(), Font::Regular, quiet, true));
    }
    if data.chevron {
        texts.push(("›", Font::Regular, quiet, true));
    }
    let fill = if focused {
        color::FILL_FOCUSED
    } else {
        color::with_alpha(color::PRIMARY, REST_FILL)
    };
    let (visual, drawn) = surface(gfx, &layout, scale, width, fill, focused, 0.0, &texts)?;
    if data.locked {
        visual.SetOpacity(if focused { LOCKED_FOCUSED } else { LOCKED })?;
    }
    let children = line.visual.Children()?;
    children.RemoveAll()?;
    children.InsertAtTop(&visual)?;
    let x = (Frame::new(&layout, scene.single).list_x * scale).round();
    let mut marks: Vec<Mark> = vec![("button", "row", [x, 0.0, width, visual.Size()?.Y], None)];
    let names = ["label"]
        .into_iter()
        .chain((!data.value.is_empty()).then_some("value"))
        .chain(data.chevron.then_some("chevron"));
    let shift = |b: [f32; 4]| [b[0] + x, b[1], b[2], b[3]];
    for (piece, name) in drawn.iter().zip(names) {
        if let Ok(r) = piece.drawn.rect() {
            marks.push((
                "text",
                name,
                shift(r),
                piece.letters.map(|(c, l)| (shift(c), shift(l))),
            ));
        }
    }
    line.marks = marks;
    line._drawn = drawn.into_iter().map(|piece| piece.drawn).collect();
    Ok(())
}

/// The focused initial circle's fill (the generator's), and a focused account caption's ink (ChangeAccountPage).
const FOCUSED_CIRCLE: u32 = 0xFFD9_DBDF;
const FOCUSED_CAPTION: u32 = 0xFF55_5555;
const CIRCLE_FILL: f32 = 0.10;

fn account_text<'a>(
    layout: &Layout,
    scale: f32,
    text: &'a str,
    font: Font,
    ink: u32,
    caption: bool,
    max: f32,
) -> Text<'a> {
    let style = if caption { layout.caption } else { layout.body };
    Text {
        text,
        font,
        size: style.size * scale,
        line: (style.line * scale).round(),
        color: ink,
        max_width: max.max(1.0),
        max_lines: 1,
        spacing: 0.0,
    }
}

/// Every account row is as wide as the widest needs with its name in the focused weight (so focus never changes the
/// width), at most `max` pixels: padding, circle, gap, name, L and the caption, the check column, padding.
fn account_width(
    gfx: &Graphics,
    layout: &Layout,
    scale: f32,
    rows: &[&Row],
    max: f32,
) -> Result<f32> {
    let px = |epx: f32| (epx * scale).round();
    let mut widest: f32 = 0.0;
    for row in rows {
        let name = gfx.text(&account_text(
            layout,
            scale,
            &row.label,
            Font::Semibold,
            color::PRIMARY,
            false,
            max,
        ))?;
        let mut w = px(layout.account_row_pad_left)
            + px(layout.bar_height)
            + px(layout.account_row_gap)
            + name.rect()?[2]
            + px(layout.account_row_gap)
            + px(layout.field_icon)
            + px(layout.account_row_pad_right);
        if !row.value.is_empty() {
            let caption = gfx.text(&account_text(
                layout,
                scale,
                &row.value,
                Font::Regular,
                TERTIARY,
                true,
                max,
            ))?;
            w += px(layout.gap_l) + caption.rect()?[2];
        }
        widest = widest.max(w.ceil());
    }
    Ok(widest.min(max))
}

/// One account row (ChangeAccountPage.AccountRow): a pill of the row height, the tab-high initial circle (or `plus`),
/// the name, the caption at the right before the check column, the check on the open account; focused, the white
/// fill and the focus line. Returns its visual, what it drew, and the name's box.
#[allow(clippy::type_complexity)]
fn account_row(
    gfx: &Graphics,
    layout: &Layout,
    scale: f32,
    width: f32,
    data: &Row,
    account: &Account,
    focused: bool,
) -> Result<(ContainerVisual, Vec<Drawn>, [f32; 4])> {
    let px = |epx: f32| (epx * scale).round();
    let height = px(layout.account_row_height);
    let radius = (height / 2.0).round();
    let visual = gfx.compositor.CreateContainerVisual()?;
    visual.SetSize(Vector2 {
        X: width,
        Y: height,
    })?;
    let children = visual.Children()?;
    let fill = if focused {
        color::FILL_FOCUSED
    } else {
        color::with_alpha(color::PRIMARY, REST_FILL)
    };
    let plate = gfx.fill(fill, width, height)?;
    plate.SetClip(&gfx.rounded_clip(width, height, radius)?)?;
    children.InsertAtTop(&plate)?;
    if focused {
        let reach = px(layout.focus_reach);
        let outline = gfx.outline(
            width + 2.0 * reach,
            height + 2.0 * reach,
            radius + reach,
            px(layout.focus_line),
        )?;
        outline.SetOffset(point(-reach, -reach))?;
        children.InsertAtTop(&outline)?;
    }
    let ink = if focused {
        color::FILL_FOCUSED_TEXT
    } else {
        color::PRIMARY
    };
    let mut drawn = Vec::new();
    let lift = px(layout.label_lift);
    let middle = |line: f32| ((height - line) / 2.0).round() - lift;
    // The circle and its initial or plus.
    let side = px(layout.bar_height);
    let left = px(layout.account_row_pad_left);
    let circle_fill = if focused {
        FOCUSED_CIRCLE
    } else {
        color::with_alpha(color::PRIMARY, CIRCLE_FILL)
    };
    let circle = gfx.fill(circle_fill, side, side)?;
    circle.SetClip(&gfx.rounded_clip(side, side, side / 2.0)?)?;
    let circle_top = ((height - side) / 2.0).round();
    circle.SetOffset(point(left, circle_top))?;
    children.InsertAtTop(&circle)?;
    match &account.initial {
        Some(initial) => {
            let letter = gfx.text(&account_text(
                layout,
                scale,
                initial,
                Font::Semibold,
                ink,
                false,
                side,
            ))?;
            let w = letter.rect()?[2];
            letter.place(
                left + ((side - w) / 2.0).round(),
                middle(px(layout.body.line)),
            )?;
            children.InsertAtTop(&letter.visual)?;
            drawn.push(letter);
        }
        None => {
            let icon_side = px(layout.field_icon);
            let plus = gfx.icon(Icon::Plus, icon_side, ink)?;
            plus.place(
                left + ((side - icon_side) / 2.0).round(),
                ((height - icon_side) / 2.0).round(),
            )?;
            children.InsertAtTop(&plus.visual)?;
            drawn.push(plus);
        }
    }
    // The check column at the right; the caption before it.
    let icon_side = px(layout.field_icon);
    let check_x = width - px(layout.account_row_pad_right) - icon_side;
    if account.current {
        let check = gfx.icon(Icon::Check, icon_side, ink)?;
        check.place(check_x, ((height - icon_side) / 2.0).round())?;
        children.InsertAtTop(&check.visual)?;
        drawn.push(check);
    }
    let name_x = left + side + px(layout.account_row_gap);
    let mut name_right = check_x - px(layout.account_row_gap);
    if !data.value.is_empty() {
        let caption_ink = if focused { FOCUSED_CAPTION } else { TERTIARY };
        let caption = gfx.text(&account_text(
            layout,
            scale,
            &data.value,
            Font::Regular,
            caption_ink,
            true,
            name_right - name_x,
        ))?;
        let w = caption.rect()?[2];
        caption.place(name_right - w, middle(px(layout.caption.line)))?;
        children.InsertAtTop(&caption.visual)?;
        name_right -= w + px(layout.gap_l);
        drawn.push(caption);
    }
    let font = if focused {
        Font::Semibold
    } else {
        Font::Medium
    };
    let name = gfx.text(&account_text(
        layout,
        scale,
        &data.label,
        font,
        ink,
        false,
        name_right - name_x,
    ))?;
    name.place(name_x, middle(px(layout.body.line)))?;
    children.InsertAtTop(&name.visual)?;
    let name_rect = name.rect()?;
    drawn.push(name);
    Ok((visual, drawn, name_rect))
}

/// The focused row's description on the bottom safe edge (caption, secondary, two lines); nothing on a category.
fn draw_description(
    gfx: &Graphics,
    content: &Content,
    scene: &mut Scene,
    category: usize,
    row: Option<usize>,
) -> Result<()> {
    let layout = scene.layout;
    let scale = scene.scale;
    let px = |epx: f32| (epx * scale).round();
    let frame = Frame::new(&layout, scene.single);
    scene.description.Children()?.RemoveAll()?;
    scene._description = None;
    scene.description_rect = None;
    let Some(text) = row.and_then(|r| {
        content
            .categories
            .get(category)
            .and_then(|c| rows(c).nth(r))
            .map(|r| r.description.as_str())
    }) else {
        return Ok(());
    };
    if text.is_empty() {
        return Ok(());
    }
    let drawn = gfx.text(&Text {
        text,
        font: Font::Regular,
        size: layout.caption.size * scale,
        line: px(layout.caption.line),
        color: color::SECONDARY,
        max_width: px(frame.list_w),
        max_lines: DESCRIPTION_LINES as _,
        spacing: 0.0,
    })?;
    drawn.place(px(frame.list_x), px(frame.description_top))?;
    scene.description.Children()?.InsertAtTop(&drawn.visual)?;
    scene.description_rect = Some(drawn.rect()?);
    scene._description = Some(drawn);
    Ok(())
}
