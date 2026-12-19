//! The shell's top bar (ShellPage TopBar, ui-spec B.4 Top bar): the wordmark and the tab group with its pills, icons,
//! the focused tab's label and cursor and the current tab's mark, drawn in its own slot over any page. The host keeps
//! every decision: which tab is current and focused and the opacities of each state (TB-7), the places and widths,
//! and focus, keys and the menus (the shell model, one focus host). There is no XAML bar behind it (step 4b-2).
//!
//! The back bar (ui-components B.4 Back bar, behavior-spec TB-9) is the same view in its own slot (`backbar`): the
//! wordmark, an optional tagline (the sign-in and profile pages' wordmark line) and one tab anchored on the content's
//! right edge, Back, with no avatar and no group.
//!
//! Cost: nothing per frame. A `set` that only changes states animates once: the pill and icon opacities over the fade
//! (TM-13, 150 ms), the focused tab's width, label, cursor and mark and the group's centring over the focus move
//! (TM-1, 120 ms), all composition animations. Anything else (new tabs, a resize) draws the bar again.

use std::time::Duration;

use windows::UI::Composition::{
    CompositionEasingFunction, CompositionRoundedRectangleGeometry, Compositor, ContainerVisual,
    ShapeVisual, SpriteVisual,
};
use windows_core::{HSTRING, Result};
use windows_numerics::{Vector2, Vector3};

use super::gfx::{Drawn, Graphics, argb, point};
use super::text::{Font, Text};
use crate::icon::Icon;
use crate::log;

super::slot::page_slot!(BarView);

/// The wordmark as the host lays it out, in epx.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wordmark {
    pub rect: [f32; 4],
    pub text: String,
    pub size: f32,
    pub line: f32,
    pub spacing: f32,
    pub color: u32,
}

/// The tabs' shared look, in epx and ARGB.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Style {
    pub center: f32,
    pub top: f32,
    pub height: f32,
    pub gap: f32,
    pub icon: f32,
    pub icon_inset: f32,
    pub label_left: f32,
    /// The label's top in the tab and its line height (XAML lifts every button label; ui-spec B.4).
    pub label_top: f32,
    pub label_line: f32,
    pub label_size: f32,
    pub label_color: u32,
    pub pill_color: u32,
    pub cursor_color: u32,
    pub cursor_width: f32,
    pub mark_color: u32,
    pub mark_height: f32,
    pub fade_ms: f32,
    pub move_ms: f32,
}

/// One tab: what it shows, its widths and marks collapsed and expanded, and its state now.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tab {
    pub icon: String,
    pub title: String,
    pub widths: [f32; 2],
    /// `[x, y, width]` collapsed and expanded.
    pub marks: [[f32; 3]; 2],
    pub state: TabState,
    /// The tab's fixed right edge (the back bar's Back): it grows toward the centre, outside the centred group.
    pub right: Option<f32>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TabState {
    pub current: bool,
    pub expanded: bool,
    /// The focus outline: the focused tab's; the tab whose menu has focus stays expanded without it (TB-8).
    pub cursor: bool,
    pub pill: f32,
    pub ink: f32,
}

/// The avatar at the bar's right end (SkylineAvatarStyle): a translucent circle, the profile's picture or initial, and
/// a ring that thickens and whitens on focus. In epx and ARGB.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Avatar {
    pub rect: [f32; 4],
    pub initial: String,
    pub size: f32,
    pub initial_color: u32,
    pub fill: u32,
    pub ring: u32,
    pub ring_focused: u32,
    pub focused: bool,
    /// The picture's file; empty for the initial.
    pub picture: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Content {
    pub avatar: Avatar,
    pub wordmark: Wordmark,
    pub style: Style,
    pub tabs: Vec<Tab>,
    /// The text-on-artwork shadow for the wordmark and icons (`[color, opacity, blur, y]`); none when opacity is 0.
    pub shade: [f32; 4],
    /// The wordmark's own shadow, the same way.
    pub wordmark_shade: [f32; 4],
    /// A regular-weight line after the wordmark ("a client for Silo" on the sign-in and profile pages); none when empty.
    pub tagline: Wordmark,
}

impl Content {
    /// The same bar apart from the tabs' states: those animate, anything else draws again.
    fn same_shape(&self, other: &Content) -> bool {
        let strip = |c: &Content| {
            let mut c = c.clone();
            for tab in &mut c.tabs {
                tab.state = TabState::default();
            }
            c.avatar = Avatar::default();
            c
        };
        strip(self) == strip(other)
    }
}

fn icon_named(name: &str) -> Icon {
    match name {
        "search" => Icon::Search,
        "film" => Icon::Film,
        "tv" => Icon::Tv,
        "music" => Icon::Music,
        "book-headphones" => Icon::BookHeadphones,
        "layers" => Icon::Layers,
        "sparkles" => Icon::Sparkles,
        "calendar" => Icon::Calendar,
        "undo-2" => Icon::Undo2,
        _ => Icon::House,
    }
}

struct TabVisual {
    container: ContainerVisual,
    pill: SpriteVisual,
    pill_shape: CompositionRoundedRectangleGeometry,
    clip_shape: CompositionRoundedRectangleGeometry,
    icon: Drawn,
    label: Drawn,
    cursor: ShapeVisual,
    cursor_shape: CompositionRoundedRectangleGeometry,
    mark: SpriteVisual,
}

pub struct BarView {
    gfx: Graphics,
    root: ContainerVisual,
    window: (f32, f32),
    /// Physical pixels per epx, from the host: the bar's slot is only the bar's height, so it can't be derived from
    /// the slot's size as a page's scale is.
    scale: f32,
    content: Content,
    tabs: Vec<TabVisual>,
    _wordmark: Option<Drawn>,
    _tagline: Option<Drawn>,
    linear: CompositionEasingFunction,
    avatar: ContainerVisual,
    avatar_drawn: Vec<Drawn>,
    /// The avatar's picture, kept while its file and size stay (one small texture).
    picture: Option<(String, u32, Drawn)>,
}

impl BarView {
    pub fn new(
        compositor: &Compositor,
        root: &ContainerVisual,
        window: (f32, f32),
        scale: f32,
        fonts: &std::path::Path,
    ) -> Result<Self> {
        Ok(Self {
            gfx: Graphics::new(compositor, fonts)?,
            root: root.clone(),
            window,
            scale,
            content: Content::default(),
            tabs: Vec::new(),
            _wordmark: None,
            _tagline: None,
            linear: windows_core::Interface::cast(&compositor.CreateLinearEasingFunction()?)?,
            avatar: compositor.CreateContainerVisual()?,
            avatar_drawn: Vec::new(),
            picture: None,
        })
    }

    fn scale(&self) -> f32 {
        self.scale
    }

    /// The slot's size in pixels and the host's scale.
    pub fn size(&self) -> ((f32, f32), f32) {
        (self.window, self.scale)
    }

    pub fn set(&mut self, content: Content) -> Result<()> {
        if content == self.content {
            return Ok(());
        }
        let animate = !self.tabs.is_empty() && content.same_shape(&self.content);
        let avatar_changed = content.avatar != self.content.avatar;
        let before = std::mem::replace(&mut self.content, content);
        if animate {
            self.animate(&before)?;
            if avatar_changed {
                self.draw_avatar()?;
            }
            Ok(())
        } else {
            self.draw()
        }
    }

    /// Tab `index`'s centre in epx with every tab at its state's width (where its menu hangs).
    pub fn tab_center(&self, index: usize) -> Option<f32> {
        let tab = self.content.tabs.get(index)?;
        let left = *self.lefts().get(index)?;
        Some(left + tab.widths[usize::from(tab.state.expanded)] / 2.0)
    }

    /// Where a toast goes in this bar (ui-components B.3 item 6), in the slot's epx: the rightmost control (the avatar,
    /// or the back bar's Back at its widest) and the leftmost the toast may reach (the tab group's right edge at its
    /// widest, else the wordmark's). None before that control has a place.
    pub fn toast_room(&self) -> Option<([f32; 4], f32)> {
        let style = &self.content.style;
        let avatar = self.content.avatar.rect;
        let control = if avatar[2] > 0.0 && avatar[3] > 0.0 {
            avatar
        } else {
            let (tab, right) = self
                .content
                .tabs
                .iter()
                .find_map(|t| t.right.map(|right| (t, right)))?;
            crate::bar::widest(right, style.top, style.height, tab.widths[1])
        };
        let widths: Vec<[f32; 2]> = self
            .content
            .tabs
            .iter()
            .filter(|t| t.right.is_none())
            .map(|t| t.widths)
            .collect();
        let wordmark = &self.content.wordmark.rect;
        let limit = crate::toast::tabs_right(style.center, style.gap, &widths)
            .unwrap_or(wordmark[0] + wordmark[2]);
        Some((control, limit))
    }

    /// The avatar drawn again: its circle, picture or initial, and ring.
    fn draw_avatar(&mut self) -> Result<()> {
        let children = self.avatar.Children()?;
        children.RemoveAll()?;
        self.avatar_drawn.clear();
        let scale = self.scale;
        let px = |v: f32| (v * scale).round();
        let a = self.content.avatar.clone();
        let [x, y, w, _] = a.rect;
        let side = px(w);
        if side < 1.0 {
            return Ok(());
        }
        let (left, top) = (px(x), px(y));
        let fill = self
            .gfx
            .draw_box((side, side), side / 2.0, a.fill, (0, 0.0))?;
        fill.place(left, top)?;
        children.InsertAtTop(&fill.visual)?;
        self.avatar_drawn.push(fill);
        if !a.picture.is_empty() {
            let reuse = matches!(&self.picture, Some((path, s, _)) if *path == a.picture && *s == side as u32);
            if !reuse {
                self.picture =
                    super::round::round_picture(&self.gfx, std::path::Path::new(&a.picture), side)
                        .map(|drawn| (a.picture.clone(), side as u32, drawn));
            }
            if let Some((_, _, drawn)) = &self.picture {
                drawn.visual.SetOffset(point(left, top))?;
                children.InsertAtTop(&drawn.visual)?;
            }
        } else {
            self.picture = None;
            if !a.initial.is_empty() {
                let size = a.size * scale;
                let text = self.gfx.text(&Text {
                    text: &a.initial,
                    font: Font::Bold,
                    size,
                    line: size.ceil(),
                    color: a.initial_color,
                    max_width: side,
                    max_lines: 1,
                    spacing: 0.0,
                })?;
                let [_, _, tw, th] = text.rect()?;
                text.place(
                    (left + (side - tw) / 2.0).round(),
                    (top + (side - th) / 2.0).round(),
                )?;
                let s = self.content.shade;
                if s[1] > 0.0 {
                    self.gfx.shadowed(
                        &text,
                        &super::gfx::Shade {
                            color: s[0] as u32,
                            opacity: s[1],
                            blur: s[2] * scale,
                            y: s[3] * scale,
                        },
                    )?;
                }
                children.InsertAtTop(&text.visual)?;
                self.avatar_drawn.push(text);
            }
        }
        let (ring, line) = if a.focused {
            (a.ring_focused, 2.0)
        } else {
            (a.ring, 1.0)
        };
        let ring =
            self.gfx
                .draw_box((side, side), side / 2.0, 0, (ring, (line * scale).round()))?;
        ring.place(left, top)?;
        children.InsertAtTop(&ring.visual)?;
        self.avatar_drawn.push(ring);
        Ok(())
    }

    pub fn resize(&mut self, window: (f32, f32), scale: f32) -> Result<()> {
        if window != self.window || scale != self.scale {
            self.window = window;
            self.scale = scale;
            self.draw()?;
        }
        Ok(())
    }

    /// The slot's drawing surfaces and shadows, for the stats.
    pub fn memory(&self) -> super::system::Memory {
        self.gfx.memory()
    }

    pub fn recover(&mut self) {
        if self.gfx.is_lost() {
            log::write("graphics device lost: rebuilding the top bar");
            if self.gfx.recreate_device().is_ok() {
                // A matching file and size cannot reuse a surface from the lost device.
                self.picture = None;
                let _ = self.draw();
            }
        }
    }

    /// Each tab's left edge, in epx, with every tab at its state's width.
    fn lefts(&self) -> Vec<f32> {
        let style = &self.content.style;
        let places: Vec<crate::bar::Place> = self
            .content
            .tabs
            .iter()
            .map(|t| crate::bar::Place {
                width: t.widths[usize::from(t.state.expanded)],
                right: t.right,
            })
            .collect();
        crate::bar::lefts(style.center, style.gap, &places)
    }

    fn draw(&mut self) -> Result<()> {
        let children = self.root.Children()?;
        children.RemoveAll()?;
        self.tabs.clear();
        self._wordmark = None;
        self._tagline = None;
        children.InsertAtTop(&self.avatar)?;
        self.draw_avatar()?;
        let scale = self.scale();
        let px = |v: f32| (v * scale).round();
        let content = self.content.clone();
        let shade = (content.shade[1] > 0.0).then(|| super::gfx::Shade {
            color: content.shade[0] as u32,
            opacity: content.shade[1],
            blur: content.shade[2] * scale,
            y: content.shade[3] * scale,
        });
        let wordmark_shade = (content.wordmark_shade[1] > 0.0).then(|| super::gfx::Shade {
            color: content.wordmark_shade[0] as u32,
            opacity: content.wordmark_shade[1],
            blur: content.wordmark_shade[2] * scale,
            y: content.wordmark_shade[3] * scale,
        });
        let w = &content.wordmark;
        if !w.text.is_empty() {
            let drawn = self.gfx.text(&Text {
                text: &w.text,
                font: Font::Bold,
                size: w.size * scale,
                line: px(w.line),
                color: w.color,
                max_width: px(w.rect[2]) + 2.0 * px(w.spacing) + 4.0,
                max_lines: 1,
                spacing: w.spacing * scale,
            })?;
            drawn.place(px(w.rect[0]), px(w.rect[1]))?;
            if let Some(shade) = &wordmark_shade {
                self.gfx.shadowed(&drawn, shade)?;
            }
            children.InsertAtTop(&drawn.visual)?;
            self._wordmark = Some(drawn);
        }
        let t = &content.tagline;
        if !t.text.is_empty() {
            let drawn = self.gfx.text(&Text {
                text: &t.text,
                font: Font::Regular,
                size: t.size * scale,
                line: px(t.line),
                color: t.color,
                max_width: px(t.rect[2]) + 4.0,
                max_lines: 1,
                spacing: t.spacing * scale,
            })?;
            drawn.place(px(t.rect[0]), px(t.rect[1]))?;
            children.InsertAtTop(&drawn.visual)?;
            self._tagline = Some(drawn);
        }
        let style = &content.style;
        let (height, radius) = (px(style.height), px(style.height) / 2.0);
        let lefts = self.lefts();
        let compositor = self.gfx.compositor.clone();
        for (tab, left) in content.tabs.iter().zip(lefts) {
            let width = px(tab.widths[usize::from(tab.state.expanded)]);
            let container = compositor.CreateContainerVisual()?;
            container.SetOffset(point(px(left), px(style.top)))?;
            // The pill, as wide as the tab, and the same shape clipping the label to it.
            let pill_shape = compositor.CreateRoundedRectangleGeometry()?;
            pill_shape.SetSize(Vector2 {
                X: width,
                Y: height,
            })?;
            pill_shape.SetCornerRadius(Vector2 {
                X: radius,
                Y: radius,
            })?;
            let pill = compositor.CreateSpriteVisual()?;
            pill.SetBrush(&compositor.CreateColorBrushWithColor(argb(style.pill_color))?)?;
            pill.SetSize(Vector2 {
                X: px(tab.widths[1].max(tab.widths[0])),
                Y: height,
            })?;
            pill.SetClip(&compositor.CreateGeometricClipWithGeometry(&pill_shape)?)?;
            pill.SetOpacity(tab.state.pill)?;
            container.Children()?.InsertAtTop(&pill)?;
            let icon = self
                .gfx
                .icon(icon_named(&tab.icon), px(style.icon), style.label_color)?;
            icon.place(px(style.icon_inset), px(style.icon_inset))?;
            icon.visual.SetOpacity(tab.state.ink)?;
            if let Some(shade) = &shade {
                self.gfx.shadowed(&icon, shade)?;
            }
            container.Children()?.InsertAtTop(&icon.visual)?;
            let label = self.gfx.text(&Text {
                text: &tab.title,
                font: Font::Regular,
                size: style.label_size * scale,
                line: px(style.label_line),
                color: style.label_color,
                max_width: px(tab.widths[1]),
                max_lines: 1,
                spacing: 0.0,
            })?;
            let clip_shape = compositor.CreateRoundedRectangleGeometry()?;
            clip_shape.SetSize(Vector2 {
                X: width,
                Y: height,
            })?;
            clip_shape.SetCornerRadius(Vector2 {
                X: radius,
                Y: radius,
            })?;
            let label_box = compositor.CreateContainerVisual()?;
            label_box.SetSize(Vector2 {
                X: px(tab.widths[1].max(tab.widths[0])),
                Y: height,
            })?;
            label_box.SetClip(&compositor.CreateGeometricClipWithGeometry(&clip_shape)?)?;
            label.place(px(style.label_left), px(style.label_top))?;
            label
                .visual
                .SetOpacity(if tab.state.expanded { 1.0 } else { 0.0 })?;
            label_box.Children()?.InsertAtTop(&label.visual)?;
            container.Children()?.InsertAtTop(&label_box)?;
            let line = px(style.cursor_width).max(1.0);
            let cursor_shape = compositor.CreateRoundedRectangleGeometry()?;
            cursor_shape.SetOffset(Vector2 {
                X: line / 2.0,
                Y: line / 2.0,
            })?;
            cursor_shape.SetSize(Vector2 {
                X: width - line,
                Y: height - line,
            })?;
            cursor_shape.SetCornerRadius(Vector2 {
                X: radius - line / 2.0,
                Y: radius - line / 2.0,
            })?;
            let stroke = compositor.CreateSpriteShapeWithGeometry(&cursor_shape)?;
            stroke
                .SetStrokeBrush(&compositor.CreateColorBrushWithColor(argb(style.cursor_color))?)?;
            stroke.SetStrokeThickness(line)?;
            let cursor = compositor.CreateShapeVisual()?;
            cursor.SetSize(Vector2 {
                X: px(tab.widths[1].max(tab.widths[0])),
                Y: height,
            })?;
            cursor.Shapes()?.Append(&stroke)?;
            cursor.SetOpacity(if tab.state.cursor { 1.0 } else { 0.0 })?;
            container.Children()?.InsertAtTop(&cursor)?;
            let [mx, my, mw] = tab.marks[usize::from(tab.state.expanded)];
            let mark_h = px(style.mark_height).max(1.0);
            let mark = compositor.CreateSpriteVisual()?;
            mark.SetBrush(&compositor.CreateColorBrushWithColor(argb(style.mark_color))?)?;
            mark.SetSize(Vector2 {
                X: px(mw),
                Y: mark_h,
            })?;
            mark.SetOffset(point(px(mx), px(my)))?;
            mark.SetIsVisible(tab.state.current)?;
            container.Children()?.InsertAtTop(&mark)?;
            children.InsertAtTop(&container)?;
            self.tabs.push(TabVisual {
                container,
                pill,
                pill_shape,
                clip_shape,
                icon,
                label,
                cursor,
                cursor_shape,
                mark,
            });
        }
        Ok(())
    }

    /// The states changed, nothing else: fades and the focus move run as composition animations.
    fn animate(&mut self, before: &Content) -> Result<()> {
        let scale = self.scale();
        let px = |v: f32| (v * scale).round();
        let style = self.content.style.clone();
        let height = px(style.height);
        let line = px(style.cursor_width).max(1.0);
        let fade = Duration::from_secs_f32(style.fade_ms.max(1.0) / 1000.0);
        let moves = Duration::from_secs_f32(style.move_ms.max(1.0) / 1000.0);
        let lefts = self.lefts();
        let compositor = self.gfx.compositor.clone();
        let scalar =
            |visual: &windows::UI::Composition::Visual, to: f32, time: Duration| -> Result<()> {
                let run = compositor.CreateScalarKeyFrameAnimation()?;
                run.InsertKeyFrameWithEasingFunction(1.0, to, &self.linear)?;
                run.SetDuration(time.into())?;
                visual.StartAnimation(&HSTRING::from("Opacity"), &run)
            };
        let vector2 = |object: &windows::UI::Composition::CompositionObject,
                       property: &str,
                       to: Vector2|
         -> Result<()> {
            let run = compositor.CreateVector2KeyFrameAnimation()?;
            run.InsertKeyFrameWithEasingFunction(1.0, to, &self.linear)?;
            run.SetDuration(moves.into())?;
            object.StartAnimation(&HSTRING::from(property), &run)
        };
        let vector3 = |object: &windows::UI::Composition::CompositionObject,
                       property: &str,
                       to: Vector3|
         -> Result<()> {
            let run = compositor.CreateVector3KeyFrameAnimation()?;
            run.InsertKeyFrameWithEasingFunction(1.0, to, &self.linear)?;
            run.SetDuration(moves.into())?;
            object.StartAnimation(&HSTRING::from(property), &run)
        };
        use windows_core::Interface;
        for (i, (tab, left)) in self.content.tabs.iter().zip(lefts).enumerate() {
            let (Some(view), Some(old)) = (self.tabs.get(i), before.tabs.get(i)) else {
                continue;
            };
            let (now, was) = (tab.state, old.state);
            if now.pill != was.pill {
                scalar(&view.pill.cast()?, now.pill, fade)?;
            }
            if now.ink != was.ink {
                scalar(&view.icon.visual.cast()?, now.ink, fade)?;
            }
            view.mark.SetIsVisible(now.current)?;
            vector3(
                &view.container.cast()?,
                "Offset",
                point(px(left), px(style.top)),
            )?;
            if now.cursor != was.cursor {
                let shown = if now.cursor { 1.0 } else { 0.0 };
                scalar(&view.cursor.cast()?, shown, moves)?;
            }
            if now.expanded != was.expanded {
                let width = px(tab.widths[usize::from(now.expanded)]);
                let shown = if now.expanded { 1.0 } else { 0.0 };
                vector2(
                    &view.pill_shape.cast()?,
                    "Size",
                    Vector2 {
                        X: width,
                        Y: height,
                    },
                )?;
                vector2(
                    &view.clip_shape.cast()?,
                    "Size",
                    Vector2 {
                        X: width,
                        Y: height,
                    },
                )?;
                vector2(
                    &view.cursor_shape.cast()?,
                    "Size",
                    Vector2 {
                        X: width - line,
                        Y: height - line,
                    },
                )?;
                scalar(&view.label.visual.cast()?, shown, moves)?;
                let [mx, my, mw] = tab.marks[usize::from(now.expanded)];
                vector2(
                    &view.mark.cast()?,
                    "Size",
                    Vector2 {
                        X: px(mw),
                        Y: px(style.mark_height).max(1.0),
                    },
                )?;
                vector3(&view.mark.cast()?, "Offset", point(px(mx), px(my)))?;
            }
        }
        Ok(())
    }
}
