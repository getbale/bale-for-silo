//! The Calendar's header (ui-pages.md B.2 item 6), drawn for a page that keeps every decision (native/bale-app's
//! `calendar_page`): the month button and the filter on the button line, and the seven-day strip under it with the
//! selected day in the middle slot. The page sends the strip's days and their places (epx), and says how many days the
//! selection moved so the strip slides. Under the strip, the selected day (calendar_day): its releases, or the loading
//! tiles, the empty day or the error. The month picker (calendar_picker) lies over the shell, in a container of its own
//! that the host gives; while it is open every key is the picker's. Events: a button chosen, a day step, the grid
//! entered, focus, a release opened, Retry, the pictures wanted, the picker's keys.

use std::path::PathBuf;
use std::sync::Arc;

use windows::UI::Composition::{Compositor, ContainerVisual};
use windows_core::{Interface, Result};
use windows_numerics::Vector2;

use super::calendar_day::{DayGrid, DayMove};
use super::calendar_picker;
use super::gfx::{Drawn, Graphics, point};
use super::motion::Motion;
use super::pictures::{Loader, UploadBudget};
use super::system::{GpuMemory, Memory, UiThread};
use super::text::{Font, Text};
use crate::calendar::{At, Header, Move, PickerKeys, week_step};
use crate::calendar_content::{Content, DayContent, Event, Picker};
use crate::card_press::TimedCards;
use crate::icon::{Glyph, Icon};
use crate::input::{Action, Press};
use crate::layout::{Layout, TextSize, XBOX, color, scale_for, timing};
use crate::log;
use crate::trueline::{Item as Part, Rect, Screen};

super::slot::page_slot!(CalendarView);

/// LayoutColors: the pill fills and the quiet pill label; LayoutTokens.CalendarWeekdayOpacity.
pub(super) const PILL_REST: f32 = 0.10;
pub(super) const PILL_SELECTED: f32 = 0.20;
const PILL_LABEL_REST: f32 = 0.60;
const WEEKDAY_OPACITY: f32 = 0.75;
/// The strip's middle slot (CalendarDayViewState.StripCenter).
pub const CENTER: usize = 3;

type Mark = (String, &'static str, String, [f32; 4]);

pub struct CalendarView {
    gfx: Graphics,
    motion: Motion,
    ui: UiThread,
    events: Arc<dyn Fn(Event) + Send + Sync>,
    /// The header's visuals, redrawn whole; the day's live under them.
    head: ContainerVisual,
    day: DayGrid,
    /// The month picker while it is open.
    picker: Option<Picker>,
    picker_keys: PickerKeys,
    /// Where the picker is drawn: a container over the shell, and its size in pixels.
    over_shell: Option<(ContainerVisual, (f32, f32))>,
    /// What keeps the drawn picker's surfaces alive.
    _picker_drawn: Vec<Drawn>,
    window: (f32, f32),
    content: Content,
    model: Header,
    timed_cards: TimedCards,
    active: bool,
    rebuilding: bool,
    _drawn: Vec<Drawn>,
    marks: Vec<Mark>,
}

impl CalendarView {
    pub fn new(
        compositor: &Compositor,
        root: &ContainerVisual,
        window: (f32, f32),
        fonts: &std::path::Path,
        ui: UiThread,
        events: Arc<dyn Fn(Event) + Send + Sync>,
    ) -> Result<Self> {
        let gfx = Graphics::new(compositor, fonts)?;
        let notify = ui.clone();
        let loader = Loader::new(move || {
            notify.post_idle(|| {
                with("pictures", CalendarView::show_pictures);
            });
        })
        .map_err(|error| {
            windows_core::Error::new(windows::Win32::Foundation::E_FAIL, error.to_string())
        })?;
        let day = DayGrid::new(&gfx, loader)?;
        let head = compositor.CreateContainerVisual()?;
        root.Children()?.InsertAtTop(day.visual())?;
        root.Children()?.InsertAtTop(&head)?;
        Ok(Self {
            gfx,
            motion: Motion::new(compositor)?,
            ui,
            events,
            head,
            day,
            picker: None,
            picker_keys: PickerKeys::default(),
            over_shell: None,
            _picker_drawn: Vec::new(),
            window,
            content: Content::default(),
            model: Header::default(),
            timed_cards: TimedCards::default(),
            active: true,
            rebuilding: false,
            _drawn: Vec::new(),
            marks: Vec::new(),
        })
    }

    fn send(&self, event: Event) {
        let events = self.events.clone();
        self.ui.post(move || events(event));
    }

    /// The header as it is now; `slide` days the selection moved since the last call: the strip slides that far.
    pub fn set(&mut self, content: Content, slide: i32) -> Result<()> {
        if content == self.content && slide == 0 {
            return Ok(());
        }
        self.content = content;
        self.draw(slide)
    }

    /// Opens the month picker, draws it anew, or closes it. It shows once it has a place over the shell.
    pub fn set_picker(&mut self, picker: Option<Picker>) -> Result<()> {
        if picker == self.picker {
            return Ok(());
        }
        if picker.is_none() {
            self.picker_keys = PickerKeys::default();
        }
        self.picker = picker;
        self.draw_picker()
    }

    /// The container over the shell that the picker is drawn in, and its size in pixels; None takes it back.
    pub fn set_over_shell(&mut self, place: Option<(ContainerVisual, (f32, f32))>) -> Result<()> {
        if let Some((before, _)) = self.over_shell.take() {
            before.Children()?.RemoveAll()?;
        }
        self.over_shell = place;
        self.draw_picker()
    }

    pub fn picker(&self) -> Option<&Picker> {
        self.picker.as_ref()
    }

    fn draw_picker(&mut self) -> Result<()> {
        let Some((root, size)) = &self.over_shell else {
            self._picker_drawn = Vec::new();
            return Ok(());
        };
        let drawn = match &self.picker {
            Some(picker) => calendar_picker::draw(&self.gfx, root, *size, picker),
            None => root
                .Children()
                .and_then(|children| children.RemoveAll())
                .map(|()| Vec::new()),
        };
        self._picker_drawn = drawn.inspect_err(|_| self.send(Event::PickerFailed))?;
        Ok(())
    }

    /// A key before the rules of the page under the picker. True: it is dealt with.
    pub fn key(&mut self, press: Press) -> bool {
        let event = if self.picker.is_some() {
            let Some(input) = self.picker_keys.take(press) else {
                return false;
            };
            input.map(Event::Picker)
        } else {
            let days = week_step(press).filter(|_| self.model.at() == At::Strip);
            let Some(days) = days else {
                return false;
            };
            Some(Event::Step(days))
        };
        if let Some(event) = event {
            self.send(event);
        }
        true
    }

    /// From now on Select and Menu on a card are told as they are pressed ([`Event::Press`]), and open nothing.
    pub fn time_cards(&mut self) {
        self.timed_cards.start();
    }

    /// Gives a key to the cards' own timing before the page has it. True: nothing else is to be done with it.
    pub fn card_key(&mut self, key: i32, is_down: bool, is_repeat: bool) -> bool {
        let is_on_card = self.model.at() == At::Grid && self.day.focused_card().is_some();
        let (is_taken, press) = self.timed_cards.key(key, is_down, is_repeat, is_on_card);
        if let Some(press) = press {
            self.send(Event::Press(press));
        }
        is_taken
    }

    /// The day under the strip as it is now.
    pub fn set_day(&mut self, day: DayContent) -> Result<()> {
        let layout = Layout::new(XBOX);
        let scale = scale_for(self.window, &XBOX);
        let wanted = self.day.set(&self.gfx, &self.motion, &layout, scale, day)?;
        self.want(wanted);
        // Focus on a day that lost what it focused (another day loaded, empty) goes to the strip.
        if self.model.at() == At::Grid && !self.day.focusable() {
            self.model.focus(At::Strip);
            self.day
                .set_focused(&self.gfx, &self.motion, &layout, false)?;
            self.draw(0)?;
            self.tell();
        }
        Ok(())
    }

    fn want(&self, keys: Vec<String>) {
        if !keys.is_empty() {
            self.send(Event::Want(keys));
        }
    }

    /// The file of the picture `key`; none: it can't be had.
    pub fn picture(&mut self, key: &str, path: Option<PathBuf>) -> Result<()> {
        self.day.picture(&Layout::new(XBOX), key, path);
        Ok(())
    }

    /// Uploads decoded pictures, a few milliseconds at a time.
    fn show_pictures(&mut self) -> Result<()> {
        let budget = UploadBudget::start();
        while let Some((id, picture)) = self.day.loader().take_finished() {
            match picture {
                Ok(pixels) => self
                    .day
                    .show_picture(&self.gfx, &self.motion, id, &pixels)?,
                Err(error) => self.day.log_failure(id, &error),
            }
            if budget.spent() {
                self.ui.post_idle(|| {
                    with("pictures", CalendarView::show_pictures);
                });
                break;
            }
        }
        Ok(())
    }

    /// Focus on `at`; on the grid, card `index` (or Retry). Focus stays where it is when the day has nothing to
    /// focus.
    pub fn focus(&mut self, at: At, index: usize) -> Result<()> {
        let layout = Layout::new(XBOX);
        if at == At::Grid {
            let Some(wanted) = self
                .day
                .focus_card(&self.gfx, &self.motion, &layout, index)?
            else {
                return Ok(());
            };
            self.want(wanted);
        } else if self.model.at() == At::Grid {
            self.day
                .set_focused(&self.gfx, &self.motion, &layout, false)?;
        }
        if self.model.focus(at) {
            self.draw(0)?;
        }
        self.tell();
        Ok(())
    }

    pub fn input(&mut self, action: Action) -> Result<Move> {
        if self.model.at() == At::Grid {
            let layout = Layout::new(XBOX);
            let (moved, wanted) = self.day.input(&self.gfx, &self.motion, &layout, action)?;
            self.want(wanted);
            return Ok(match moved {
                DayMove::Moved => {
                    self.tell();
                    Move::Moved
                }
                DayMove::Open(i) => {
                    if let Some(id) = self.day.id(i) {
                        self.send(Event::Open(i, id));
                    }
                    Move::Moved
                }
                DayMove::Retry => {
                    self.send(Event::Retry);
                    Move::Moved
                }
                DayMove::Leave => {
                    self.day
                        .set_focused(&self.gfx, &self.motion, &layout, false)?;
                    self.model.focus(At::Strip);
                    self.draw(0)?;
                    self.tell();
                    Move::Moved
                }
                DayMove::Nothing => Move::Nothing,
            });
        }
        let moved = self.model.apply(action);
        match moved {
            Move::Moved => {
                self.draw(0)?;
                self.tell();
            }
            Move::Chosen(at) => self.send(Event::Chosen(at, self.button_rect(at))),
            Move::Step(days) => self.send(Event::Step(days)),
            Move::Enter => self.send(Event::Enter),
            _ => {}
        }
        Ok(moved)
    }

    fn name_of(&self, at: At) -> String {
        match at {
            At::Month => self.content.month.clone(),
            At::Filter => self.content.filter.clone(),
            At::Strip => self
                .content
                .days
                .get(CENTER)
                .map(|d| d.name.clone())
                .unwrap_or_default(),
            At::Grid => self.day.focus_name(),
        }
    }

    fn tell(&self) {
        let at = self.model.at();
        let index = match at {
            At::Grid => self
                .day
                .focused_index()
                .map_or(-1, |i| i32::try_from(i).unwrap_or(i32::MAX)),
            _ => -1,
        };
        self.send(Event::Focus(at, index, self.name_of(at)));
    }

    /// The day's state, its card count, the cards made and those with their picture.
    pub fn day_stats(&self) -> (&'static str, usize, usize, usize) {
        self.day.stats()
    }

    pub fn focused_card(&self) -> Option<usize> {
        (self.model.at() == At::Grid)
            .then(|| self.day.focused_index())
            .flatten()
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
            if !active {
                self.timed_cards.forget();
            }
            self.draw(0)?;
            let on_grid = active && self.model.at() == At::Grid;
            self.day
                .set_focused(&self.gfx, &self.motion, &Layout::new(XBOX), on_grid)?;
        }
        Ok(())
    }

    pub fn resize(&mut self, window: (f32, f32)) -> Result<()> {
        if window != self.window {
            self.window = window;
            self.draw(0)?;
            let day = self.day.current().clone();
            let scale = scale_for(self.window, &XBOX);
            let layout = Layout::new(XBOX);
            let wanted = self.day.set(&self.gfx, &self.motion, &layout, scale, day)?;
            self.want(wanted);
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
            log::failure("graphics device lost: rebuilding the calendar header");
            self.rebuilding = true;
            self.ui.post_idle(|| {
                with("rebuild", CalendarView::rebuild);
            });
        }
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
        self.head.Children()?.RemoveAll()?;
        self.gfx.recreate_device()?;
        self.draw(0)?;
        self.draw_picker()?;
        let wanted = self
            .day
            .rebuild(&self.gfx, &self.motion, &Layout::new(XBOX))?;
        self.want(wanted);
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn label(
        gfx: &Graphics,
        text: &str,
        font: Font,
        style: TextSize,
        scale: f32,
        line: f32,
        ink: u32,
        max: f32,
    ) -> Result<Drawn> {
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
    }

    fn draw(&mut self, slide: i32) -> Result<()> {
        self.head.Children()?.RemoveAll()?;
        self.marks.clear();
        if self.content.days.is_empty() {
            self._drawn = Vec::new();
            return Ok(());
        }
        let layout = Layout::new(XBOX);
        let scale = scale_for(self.window, &XBOX);
        let px = |epx: f32| (epx * scale).round();
        let root = self.head.Children()?;
        let mut drawn = Vec::new();
        let places = self.content.places.clone();
        let focus = self.active.then(|| self.model.at());
        let line = px(layout.focus_line);
        let rest_ink = color::with_alpha(color::PRIMARY, PILL_LABEL_REST);

        // The button line (B.4 pills: white 10 %, the label and its icon at 60 % until focused, the cursor line
        // inside on focus). The month button on the left with the calendar-days icon; the filter on the right, its
        // label then the ▾.
        let height = px(places.pill);
        let radius = (height / 2.0).round();
        let pad = px(layout.gap_m);
        let gap = px(layout.gap_s);
        let max = px(places.max_button);
        let (line_left, line_top, line_right) =
            (px(places.line.0), px(places.line.1), px(places.line.2));
        let mut button = |at: At, label: &str| -> Result<(ContainerVisual, f32)> {
            let focused = focus == Some(at);
            let ink = if focused { color::PRIMARY } else { rest_ink };
            let visual = self.gfx.compositor.CreateContainerVisual()?;
            let mut parts = Vec::new();
            let mut x = pad;
            let icon = px(layout.body.size);
            if at == At::Month {
                let glyph = self.gfx.icon(Icon::CalendarDays, icon, ink)?;
                glyph.place(x, ((height - icon) / 2.0).round())?;
                x += icon + gap;
                parts.push(glyph);
            }
            let (cw, ch, cdown) = (px(places.caret.0), px(places.caret.1), px(places.caret.2));
            let room = max
                - 2.0 * pad
                - if at == At::Month {
                    icon + gap
                } else {
                    cw + gap
                };
            let text = Self::label(
                &self.gfx,
                label,
                Font::Regular,
                layout.body,
                scale,
                height,
                ink,
                room,
            )?;
            text.place(x, 0.0)?;
            x += text.visual.Size()?.X - 2.0 * text.inset as f32;
            parts.push(text);
            if at == At::Filter {
                x += gap;
                let caret = self.gfx.glyph(Glyph::Caret, cw, ink)?;
                caret.place(x, ((height - ch) / 2.0 + cdown).round())?;
                x += cw;
                parts.push(caret);
            }
            let width = (x + pad).min(max);
            visual.SetSize(Vector2 {
                X: width,
                Y: height,
            })?;
            let children = visual.Children()?;
            let fill =
                self.gfx
                    .fill(color::with_alpha(color::PRIMARY, PILL_REST), width, height)?;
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
                    line,
                )?)?;
            }
            drawn.extend(parts);
            Ok((visual, width))
        };
        let month = self.content.month.clone();
        let filter = self.content.filter.clone();
        let (visual, w) = button(At::Month, &month)?;
        visual.SetOffset(point(line_left, line_top))?;
        root.InsertAtTop(&visual)?;
        self.marks.push((
            "month".into(),
            "button",
            month,
            [line_left, line_top, w, height],
        ));
        let (visual, w) = button(At::Filter, &filter)?;
        visual.SetOffset(point(line_right - w, line_top))?;
        root.InsertAtTop(&visual)?;
        self.marks.push((
            "filter".into(),
            "button",
            filter,
            [line_right - w, line_top, w, height],
        ));

        // The strip: seven two-line pills, the middle one selected; the outer ones fade. It slides from where the
        // previous selection was, clipped to its own width.
        let (day_w, day_h) = (px(places.day.0), px(places.day.1));
        let day_gap = px(places.gap);
        let pitch = day_w + day_gap;
        let count = self.content.days.len() as f32;
        let strip_w = count * day_w + (count - 1.0) * day_gap;
        let (strip_x, strip_y) = (px(places.strip.0), px(places.strip.1));
        let viewport = self.gfx.compositor.CreateContainerVisual()?;
        viewport.SetOffset(point(strip_x, strip_y))?;
        viewport.SetSize(Vector2 {
            X: strip_w,
            Y: day_h,
        })?;
        viewport.SetClip(&self.gfx.compositor.CreateInsetClip()?)?;
        let row = self.gfx.compositor.CreateContainerVisual()?;
        row.SetSize(Vector2 {
            X: strip_w,
            Y: day_h,
        })?;
        let pill_radius = (day_h / 2.0).round();
        let caption_line = px(layout.caption.line);
        let body_line = px(layout.body.line);
        let labels_top = ((day_h - caption_line - body_line) / 2.0).round();
        let (today_w, today_h, today_bottom) = (
            px(places.today.0),
            px(places.today.1).max(1.0),
            px(places.today.2),
        );
        for (k, day) in self.content.days.clone().iter().enumerate() {
            let selected = k == CENTER;
            let focused = selected && focus == Some(At::Strip);
            let bright = selected || focused;
            let ink = if bright { color::PRIMARY } else { rest_ink };
            let cell = self.gfx.compositor.CreateContainerVisual()?;
            let x = k as f32 * pitch;
            cell.SetOffset(point(x, 0.0))?;
            cell.SetSize(Vector2 { X: day_w, Y: day_h })?;
            cell.SetOpacity(day.opacity)?;
            let children = cell.Children()?;
            let fill = self.gfx.fill(
                color::with_alpha(
                    color::PRIMARY,
                    if selected { PILL_SELECTED } else { PILL_REST },
                ),
                day_w,
                day_h,
            )?;
            fill.SetClip(&self.gfx.rounded_clip(day_w, day_h, pill_radius)?)?;
            children.InsertAtTop(&fill)?;
            let ink_alpha = ((ink >> 24) as f32 / 255.0) * WEEKDAY_OPACITY;
            let weekday = Self::label(
                &self.gfx,
                &day.weekday,
                Font::Regular,
                layout.caption,
                scale,
                caption_line,
                color::with_alpha(color::PRIMARY, ink_alpha),
                day_w,
            )?;
            let ww = weekday.rect()?[2];
            weekday.place(((day_w - ww) / 2.0).round(), labels_top)?;
            children.InsertAtTop(&weekday.visual)?;
            let number_ink = if day.release {
                self.content.release_ink
            } else {
                ink
            };
            let number = Self::label(
                &self.gfx,
                &day.number,
                Font::Semibold,
                layout.body,
                scale,
                body_line,
                number_ink,
                day_w,
            )?;
            let nw = number.rect()?[2];
            number.place(((day_w - nw) / 2.0).round(), labels_top + caption_line)?;
            children.InsertAtTop(&number.visual)?;
            if day.today {
                let bar = self.gfx.fill(color::PRIMARY, today_w, today_h)?;
                bar.SetClip(&self.gfx.rounded_clip(today_w, today_h, today_h / 2.0)?)?;
                bar.SetOffset(point(
                    ((day_w - today_w) / 2.0).round(),
                    day_h - today_bottom - today_h,
                ))?;
                children.InsertAtTop(&bar)?;
            }
            if focused {
                children.InsertAtTop(&self.gfx.outline_in(
                    color::PRIMARY,
                    day_w,
                    day_h,
                    pill_radius,
                    line,
                )?)?;
            }
            drawn.push(weekday);
            drawn.push(number);
            row.Children()?.InsertAtTop(&cell)?;
            self.marks.push((
                format!("day{k}"),
                "button",
                day.name.clone(),
                [strip_x + x, strip_y, day_w, day_h],
            ));
        }
        viewport.Children()?.InsertAtTop(&row)?;
        root.InsertAtTop(&viewport)?;
        let is_near = slide.unsigned_abs() < self.content.days.len() as u32;
        if slide != 0 && is_near && self.motion.is_animated() {
            row.SetOffset(point(slide as f32 * pitch, 0.0))?;
            self.motion.slide_x(&row.cast()?, 0.0, timing::SCROLL)?;
        }
        self._drawn = drawn;
        Ok(())
    }

    /// The month button's or the filter's rect at rest, in view epx from the page's top left; zeros when not drawn.
    fn button_rect(&self, at: At) -> [f32; 4] {
        let id = match at {
            At::Month => "month",
            At::Filter => "filter",
            _ => return [0.0; 4],
        };
        let scale = scale_for(self.window, &XBOX);
        self.marks
            .iter()
            .find(|(mark_id, _, _, _)| mark_id == id)
            .map_or([0.0; 4], |(_, _, _, px)| {
                [px[0] / scale, px[1] / scale, px[2] / scale, px[3] / scale]
            })
    }

    /// The focused release card's art rect at rest, in view epx from the page's top left; `None` when no card has focus.
    pub fn focused_art(&self) -> Option<[f32; 4]> {
        let index = self.day.focused_card()?;
        let id = format!("card{index}");
        let scale = scale_for(self.window, &XBOX);
        let (_, _, px) = self
            .day
            .marks()
            .ok()?
            .into_iter()
            .find(|(mark_id, _, _)| mark_id == &id)?;
        Some([px[0] / scale, px[1] / scale, px[2] / scale, px[3] / scale])
    }

    pub fn trueline(&self) -> Option<String> {
        let layout = Layout::new(XBOX);
        let scale = scale_for(self.window, &XBOX);
        let size = (self.window.0 / scale, self.window.1 / scale);
        let mut screen = Screen::new("Rust calendar", &layout, size, false);
        let day = self.day.marks().unwrap_or_default();
        let cards = day
            .iter()
            .map(|(id, name, px)| (id.clone(), "button", name.clone(), *px));
        for (id, kind, name, px) in self.marks.iter().cloned().chain(cards) {
            let (id, kind, name, px) = (&id, kind, &name, &px);
            let mut part = Part::new(
                id.as_str(),
                kind,
                name.as_str(),
                Rect::from_px(*px, scale, (0.0, 0.0)),
            );
            if id.starts_with("day") {
                part = part.with("spaced", "strip");
            }
            if id.starts_with("card") {
                part = part.with("spaced", "releases");
            }
            screen.push(part);
        }
        Some(screen.to_json())
    }
}
