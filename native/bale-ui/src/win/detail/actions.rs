//! The title page's action row (ui-pages.md B.1 "Action row").

use super::*;

/// What an action does; the host names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionKind {
    Play,
    Restart,
    Trailer,
    /// Watchlist, its state shown by the icon (plus, or check when on the list).
    Watchlist {
        on: bool,
    },
    More,
    /// Request Detail (ui-pages B.2 item 11): Request, white and labelled.
    Request,
    /// Request while it sends: the same white button, "Requesting…"; it takes no input.
    Requesting,
    /// Request after an ended request.
    RequestAgain,
    /// Open in Library: the title's Detail page.
    OpenInLibrary,
    /// A request in progress: the status pill, icon and long label in the rest fill. Information: it takes no focus.
    Status {
        icon: Icon,
    },
    /// Cancel request: rest fill, always labelled.
    Cancel,
    /// Notify me when available / Stop notifying me (`on`): rest fill, always labelled.
    Follow {
        on: bool,
    },
    /// "Audiobooks coming soon" in Play's place (ui-pages B.1, decisions #41): white and labelled, no icon, no
    /// progress tint or time left; it takes focus, and Select does nothing.
    ComingSoon,
}

impl ActionKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Play => "play",
            Self::Restart => "restart",
            Self::Trailer => "trailer",
            Self::Watchlist { .. } => "watchlist",
            Self::More => "more",
            Self::Request => "request",
            Self::Requesting => "requesting",
            Self::RequestAgain => "request-again",
            Self::OpenInLibrary => "open",
            Self::Status { .. } => "status",
            Self::Cancel => "cancel",
            Self::Follow { .. } => "follow",
            Self::ComingSoon => "coming-soon",
        }
    }

    /// The button's icon; none for the coming-soon pill.
    fn icon(self) -> Option<Icon> {
        Some(match self {
            Self::Play => Icon::Play,
            Self::Restart | Self::RequestAgain => Icon::RotateCcw,
            Self::Trailer => Icon::SquarePlay,
            Self::Watchlist { on: false } | Self::Request | Self::Requesting => Icon::Plus,
            Self::Watchlist { on: true } => Icon::Check,
            Self::More => Icon::Ellipsis,
            Self::OpenInLibrary => Icon::Film,
            Self::Status { icon } => icon,
            Self::Cancel => Icon::X,
            Self::Follow { on: false } => Icon::Bell,
            Self::Follow { on: true } => Icon::BellOff,
            Self::ComingSoon => return None,
        })
    }

    /// The white, labelled first place (Play, and Request Detail's actions).
    pub fn white(self) -> bool {
        matches!(
            self,
            Self::Play
                | Self::Request
                | Self::Requesting
                | Self::RequestAgain
                | Self::OpenInLibrary
                | Self::ComingSoon
        )
    }

    /// Labelled at rest, not a circle (ui-pages B.2 item 11: Request Detail's actions always read).
    pub fn labelled(self) -> bool {
        self.white()
            || matches!(
                self,
                Self::Status { .. } | Self::Cancel | Self::Follow { .. }
            )
    }

    /// Takes focus (the status pill does not).
    pub fn focusable(self) -> bool {
        !matches!(self, Self::Status { .. })
    }
}

/// How many actions at the row's start take no focus (the status pill): the model's action `i` is the row's `i + lead`.
pub fn lead(actions: &[ActionItem]) -> usize {
    actions.iter().take_while(|a| !a.kind.focusable()).count()
}

/// One button of the action row (B.1 "Action row").
#[derive(Clone, Debug, PartialEq)]
pub struct ActionItem {
    pub kind: ActionKind,
    /// Play's label (Play, Resume, Play S1:E2), or the label a secondary action shows while it has focus; also its
    /// accessible name.
    pub label: String,
    /// Resume's time left, in secondary ink after the label.
    pub detail: Option<String>,
    /// Resume's watched share (0 to 1): the tint inside the white button.
    pub progress: Option<f32>,
}

/// One drawn button of the action row, its box in pixels in the page.
pub(super) struct ActionView {
    pub(super) rect: [f32; 4],
    pub(super) icon: Option<[f32; 4]>,
    pub(super) label: Option<[f32; 4]>,
    /// The label's first capital and first plain small letter (Trueline's `capital` and `low`).
    pub(super) letters: Option<([f32; 4], [f32; 4])>,
    _drawn: Vec<Drawn>,
}

impl DetailView {
    /// The action row (B.1 "Action row"): Play white and labelled; the others circles, the focused one expanded into
    /// a labelled pill; the row laid out from Play, the ring on the focused button.
    pub(super) fn show_actions(&mut self) -> Result<()> {
        let Some(scene) = &mut self.scene else {
            return Ok(());
        };
        let (layout, scale) = (scene.layout, scene.scale);
        let px = |epx: f32| (epx * scale).round();
        let gfx = &self.gfx;
        let children = scene.actions.Children()?;
        children.RemoveAll()?;
        scene.action_views.clear();
        scene.action_ring = None;
        let first = lead(&self.page.actions);
        let expanded = self.model.expanded().map(|index| index + first);
        let focused = expanded.filter(|_| self.active);
        let (h, icon_side, pad, gap) = (
            px(layout.button_height),
            px(layout.button_icon),
            px(layout.button_pad),
            px(layout.gap_s),
        );
        let top = px(layout.buttons.top);
        let lift = px(layout.label_lift);
        let mut x = px(layout.content_left);
        for (index, item) in self.page.actions.iter().enumerate() {
            let play = item.kind == ActionKind::Play;
            let (white, labelled) = (item.kind.white(), item.kind.labelled());
            let ink = if white {
                color::FILL_FOCUSED_TEXT
            } else {
                color::PRIMARY
            };
            let max_width = px(layout.content_right - layout.content_left);
            let label_text = |text, color, font| {
                one_line(text, font, layout.body.size * scale, h, color, max_width)
            };
            let show_label = labelled || (expanded == Some(index) && item.kind != ActionKind::More);
            let label = show_label
                .then(|| gfx.text(&label_text(&item.label, ink, Font::Semibold)))
                .transpose()?;
            let detail = (play && item.detail.is_some())
                .then(|| {
                    gfx.text(&label_text(
                        item.detail.as_deref().unwrap_or_default(),
                        color::TIME_LEFT,
                        Font::Regular,
                    ))
                })
                .transpose()?;
            let ink_width =
                |d: &Drawn| -> Result<f32> { Ok(d.visual.Size()?.X - 2.0 * d.inset as f32) };
            // Play: its padding, icon, label (and time left); an expanded action: the icon at the circle's own inset.
            let inset = if labelled {
                pad
            } else {
                ((h - icon_side) / 2.0).round()
            };
            let glyph = item.kind.icon();
            let has_icon = play || glyph.is_some();
            let mut width = if has_icon { inset + icon_side } else { inset };
            let mut label_at = None;
            if let Some(label) = &label {
                let lead_gap = if has_icon { gap } else { 0.0 };
                label_at = Some(width + lead_gap);
                width += lead_gap + ink_width(label)?;
            }
            let mut detail_at = None;
            if let Some(detail) = &detail {
                detail_at = Some(width + gap);
                width += gap + ink_width(detail)?;
            }
            width = if label.is_some() { width + pad } else { h };
            let button = gfx.compositor.CreateContainerVisual()?;
            button.SetOffset(point(x, top))?;
            button.SetClip(&gfx.rounded_clip(width, h, h / 2.0)?)?;
            let fill = if white {
                color::FILL_FOCUSED
            } else {
                color::FILL_REST
            };
            button.Children()?.InsertAtTop(&gfx.fill(fill, width, h)?)?;
            if let Some(progress) = item.progress.filter(|_| play) {
                let tint = (width * progress.clamp(0.0, 1.0)).round();
                if tint > 0.0 {
                    button
                        .Children()?
                        .InsertAtTop(&gfx.fill(color::PROGRESS_TINT, tint, h)?)?;
                }
            }
            let mut drawn = Vec::new();
            // B.1 (decisions #25): Play's triangle is filled; the other actions keep their outline icons.
            let icon = if play {
                Some(gfx.glyph(crate::icon::Glyph::Play, icon_side, ink)?)
            } else {
                glyph
                    .map(|glyph| gfx.icon(glyph, icon_side, ink))
                    .transpose()?
            };
            let mut icon_rect = None;
            if let Some(icon) = icon {
                let icon_x = if label.is_some() {
                    inset
                } else {
                    ((h - icon_side) / 2.0).round()
                };
                let icon_y = ((h - icon_side) / 2.0).round();
                icon.place(icon_x, icon_y)?;
                button.Children()?.InsertAtTop(&icon.visual)?;
                icon_rect = Some([x + icon_x, top + icon_y, icon_side, icon_side]);
                drawn.push(icon);
            }
            let mut label_rect = None;
            let mut letters = None;
            for (text, at) in [(label, label_at), (detail, detail_at)] {
                if let (Some(text), Some(at)) = (text, at) {
                    text.place(at, -lift)?;
                    button.Children()?.InsertAtTop(&text.visual)?;
                    if label_rect.is_none() {
                        let r = text.rect()?;
                        label_rect = Some([x + r[0], top + r[1], r[2], r[3]]);
                        if let Some((capital, low)) = crate::trueline::capital_and_low(&item.label)
                        {
                            let shown = label_text(&item.label, ink, Font::Semibold);
                            let letter = |index| -> Result<[f32; 4]> {
                                let b = gfx.letter_box(&shown, index)?;
                                Ok([x + r[0] + b[0], top + r[1] + b[1], b[2], b[3]])
                            };
                            letters = Some((letter(capital)?, letter(low)?));
                        }
                    }
                    drawn.push(text);
                }
            }
            children.InsertAtTop(&button)?;
            if focused == Some(index) {
                let reach = px(layout.focus_reach);
                let ring = gfx.outline(
                    width + 2.0 * reach,
                    h + 2.0 * reach,
                    h / 2.0 + reach,
                    px(layout.focus_line),
                )?;
                ring.SetOffset(point(x - reach, top - reach))?;
                children.InsertAtTop(&ring)?;
                scene.action_ring =
                    Some([x - reach, top - reach, width + 2.0 * reach, h + 2.0 * reach]);
            }
            scene.action_views.push(ActionView {
                rect: [x, top, width, h],
                icon: icon_rect,
                label: label_rect,
                letters,
                _drawn: drawn,
            });
            x += width + gap;
        }
        Ok(())
    }
}
