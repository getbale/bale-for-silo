//! Sizes and places of the TV surface in epx (960x540 canvas), derived from the platform inputs with the formulas of
//! docs/ui/ui-tokens.yaml. The tests compare them with docs/ui/tokens/ui-tokens.xbox.json's numbers.

/// The platform inputs (ui-tokens.md §2.1): canvas, title-safe insets and rounding step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Platform {
    pub width: f32,
    pub height: f32,
    pub safe_side: f32,
    pub safe_top: f32,
    pub step: f32,
}

pub const XBOX: Platform = Platform {
    width: 960.0,
    height: 540.0,
    safe_side: 48.0,
    safe_top: 27.0,
    step: 0.5,
};

/// A font size and its line height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextSize {
    pub size: f32,
    pub line: f32,
}

/// The slot grid of one card kind (§2.3 rule 2) and its art height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slots {
    pub count: usize,
    pub width: f32,
    pub height: f32,
    pub pitch: f32,
    pub left: f32,
    pub radius: f32,
}

/// A vertical band: top and bottom.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Band {
    pub top: f32,
    pub bottom: f32,
}

impl Band {
    pub fn height(&self) -> f32 {
        self.bottom - self.top
    }
}

/// The backdrop's frame and scrim stops (B.1 item 3).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Backdrop {
    pub left: f32,
    pub width: f32,
    pub height: f32,
    pub middle_x: f32,
    pub clear_x: f32,
    pub clear_y: f32,
    pub row_y: f32,
}

impl Backdrop {
    /// B.1 item 3, in picture coordinates. Clamp the end colours beyond the outer stops.
    pub fn scrims(self) -> [[(f32, u32); 3]; 2] {
        let page = |alpha| color::with_alpha(color::PAGE, alpha);
        let across = |x| (x - self.left) / self.width;
        [
            [
                (0.0, page(1.0)),
                (across(self.middle_x), page(color::SCRIM_MIDDLE)),
                (across(self.clear_x), page(0.0)),
            ],
            [
                (self.clear_y / self.height, page(0.0)),
                (self.row_y / self.height, page(color::SCRIM_ROW)),
                (1.0, page(1.0)),
            ],
        ]
    }
}

/// Every size the Home page reads, in epx.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    pub platform: Platform,
    pub gap_s: f32,
    pub gap_m: f32,
    pub gap_l: f32,
    pub caption: TextSize,
    pub body: TextSize,
    pub heading: TextSize,
    /// tokens `text.page_title`: the hero title without logo art.
    pub page_title: TextSize,
    pub bar_height: f32,
    pub focus_line: f32,
    pub focus_offset: f32,
    pub focus_reach: f32,
    pub safe_left: f32,
    pub safe_right: f32,
    pub safe_bottom: f32,
    /// Text on artwork's shadow (ui-tokens.yaml tokens.artwork_text_shadow, one layer since 12-11): down, blur.
    pub artwork_shadow_y: f32,
    pub artwork_shadow_blur: f32,
    pub content_left: f32,
    pub content_right: f32,
    pub poster: Slots,
    pub wide: Slots,
    /// Cast cards (ui-tokens `art.cast_height`, `cast_left_offset`): a circle `height` across in the poster's slots,
    /// `left` its art's left; the name and role are centred in the poster slot's width.
    pub cast: Slots,
    pub heading_to_art: f32,
    pub first_row_line: f32,
    pub bar_top: f32,
    pub logo: Band,
    /// Detail's action row (B.1 item 1): one L gap above the first-row line.
    pub buttons: Band,
    pub metadata: Band,
    pub synopsis: Band,
    pub details: Band,
    pub synopsis_width: f32,
    pub logo_width: f32,
    pub backdrop: Backdrop,
    pub progress_height: f32,
    /// tokens `watch_badge_size`: a watched episode's mark; and the play sign with its triangle (ui-components.md B.4).
    pub watch_badge: f32,
    pub play_sign: f32,
    pub play_sign_icon: f32,
    pub top_bar_cursor: f32,
    pub top_bar_mark_height: f32,
    pub top_bar_icon: f32,
    pub button_height: f32,
    /// An action's icon box: the body text size (B.1 "Buttons and pills with an icon").
    pub button_icon: f32,
    /// A labelled button's side padding (8u).
    pub button_pad: f32,
    /// How far a button's label is raised so its optical centre sits on the button's centre (ui-tokens.yaml
    /// `derived.label.margin_bottom` / 2).
    pub label_lift: f32,
    /// The icon in a text field (B.2 item 9's render).
    pub field_icon: f32,
    /// ui-tokens `text.dialog_title`: a dialog's or option panel's title.
    pub dialog_title: TextSize,
    /// A dialog's padding (L), corner radius (8u) and inner height at most (the safe area less the padding).
    pub dialog_padding: f32,
    pub dialog_radius: f32,
    /// Change account's rows (ProfilesLayout.Xbox): menu detail row height + 2u, the padding at each end, and the gap
    /// between the initial circle, the name and the check column.
    pub account_row_height: f32,
    pub account_row_pad_left: f32,
    pub account_row_pad_right: f32,
    pub account_row_gap: f32,
    pub dialog_inner_max_height: f32,
    /// Settings' choice panel: a third of the content width.
    pub settings_choice_panel_width: f32,
}

fn snapped(p: &Platform, x: f32) -> f32 {
    (x / p.step + 0.001).floor() * p.step
}

/// §2.1: a 270th of the canvas' height.
fn unit_of(p: &Platform) -> f32 {
    p.height / 270.0
}

fn units_of(p: &Platform, n: f32) -> f32 {
    snapped(p, n * unit_of(p))
}

impl Layout {
    pub fn new(p: Platform) -> Self {
        let snap = |x: f32| snapped(&p, x);
        let unit = unit_of(&p);
        let u = |n: f32| units_of(&p, n);
        let snap_unit = |x: f32| snap((x / unit).floor() * unit);

        let (gap_s, gap_m, gap_l) = (u(4.0), u(8.0), u(12.0));
        let text = |size: f32, line: f32| TextSize {
            size: u(size),
            line: u(line),
        };
        let (caption, body, heading) = (text(5.0, 8.0), text(6.0, 8.0), text(8.0, 10.0));
        let page_title = text(12.0, 14.0);
        let bar_height = u(14.0);
        let (focus_line, focus_offset) = (u(1.0), u(2.0));
        let focus_reach = focus_line + focus_offset;
        let safe_left = snap(p.safe_side);
        let safe_right = snap(p.width - p.safe_side);
        let safe_bottom = snap(p.height - p.safe_top);
        let content_left = safe_left + focus_reach;
        let content_right = safe_right - focus_reach;
        let content = content_right - content_left;

        let fit = |min: f32, aspect: f32, radius: f32| {
            let count = ((content + gap_m) / (u(min) + gap_m)).floor();
            let width = snap((content - (count - 1.0) * gap_m) / count);
            let spare = content - count * width - (count - 1.0) * gap_m;
            Slots {
                count: count as usize,
                width,
                height: snap(width / aspect),
                pitch: width + gap_m,
                left: content_left + snap(spare / 2.0),
                radius: u(radius),
            }
        };
        let poster = fit(44.0, 2.0 / 3.0, 3.0);
        let wide = fit(96.0, 16.0 / 9.0, 6.0);
        let cast_side = snap_unit(poster.width);
        let cast_slots = Slots {
            width: cast_side,
            height: cast_side,
            left: poster.left + snap((poster.width - cast_side) / 2.0),
            radius: cast_side / 2.0,
            ..poster
        };

        let heading_to_art = heading.line + gap_m;
        let under_art = gap_s + body.line;
        let episodes = bar_height + gap_m + wide.height + under_art;
        let cast = heading_to_art + snap_unit(poster.width) + under_art + caption.line;
        let tallest = [poster.height, wide.height]
            .map(|art| heading_to_art + art + under_art)
            .into_iter()
            .chain([episodes, cast])
            .fold(0.0, f32::max);
        let first_row_line = safe_bottom - tallest;

        // B.1: each band ends above the next band down; the button band stays empty on landings.
        let band = |bottom: f32, height: f32| Band {
            top: bottom - height,
            bottom,
        };
        let bar_top = snap(p.safe_top);
        let buttons = band(first_row_line - gap_l, u(20.0));
        let details = band(buttons.top - gap_m, body.line);
        let synopsis = band(details.top - gap_s, 2.0 * body.line);
        let metadata = band(synopsis.top - gap_s, body.line);
        let logo_bottom = metadata.top - gap_m;
        let room = logo_bottom - (bar_top + bar_height) - gap_m;
        let logo = band(logo_bottom, snap_unit(room.clamp(0.0, u(40.0))));

        let backdrop_left = content_left + snap(content / 4.0);
        Self {
            platform: p,
            gap_s,
            gap_m,
            gap_l,
            caption,
            body,
            heading,
            page_title,
            bar_height,
            focus_line,
            focus_offset,
            focus_reach,
            safe_left,
            safe_right,
            safe_bottom,
            artwork_shadow_y: u(0.5),
            artwork_shadow_blur: u(1.5),
            content_left,
            content_right,
            poster,
            wide,
            cast: cast_slots,
            heading_to_art,
            first_row_line,
            bar_top,
            logo,
            buttons,
            metadata,
            synopsis,
            details,
            synopsis_width: snap(content / 2.0),
            logo_width: snap(content * 0.4),
            backdrop: Backdrop {
                left: backdrop_left,
                width: p.width - backdrop_left,
                height: first_row_line + 4.0 * gap_m,
                middle_x: content_left + snap(content / 2.0),
                clear_x: content_left + snap(3.0 * content / 4.0),
                clear_y: details.top,
                row_y: first_row_line,
            },
            progress_height: u(1.5),
            watch_badge: u(10.0),
            play_sign: u(15.0),
            play_sign_icon: u(7.0),
            top_bar_cursor: u(1.0),
            top_bar_mark_height: u(0.75),
            top_bar_icon: u(8.0),
            button_height: u(20.0),
            button_icon: body.size,
            button_pad: u(8.0),
            label_lift: snap(2.0 * LABEL_BOX_LIFT) / 2.0,
            field_icon: u(7.0),
            dialog_title: text(10.0, 12.0),
            dialog_padding: gap_l,
            dialog_radius: u(8.0),
            account_row_height: u(26.0),
            account_row_pad_left: u(6.0),
            account_row_pad_right: gap_m + u(2.0),
            account_row_gap: gap_m - u(2.0),
            dialog_inner_max_height: safe_bottom - bar_top - 2.0 * gap_l,
            settings_choice_panel_width: snap(content / 3.0),
        }
    }

    pub fn safe_top(&self) -> f32 {
        self.bar_top
    }

    /// `n` of the layout's units (§2.1), for a size that only one part of the app has.
    pub fn units(&self, n: f32) -> f32 {
        units_of(&self.platform, n)
    }

    /// A row's height from its heading to the end of its card titles.
    pub fn row_height(&self, slots: &Slots) -> f32 {
        self.heading_to_art + slots.height + self.gap_s + self.body.line
    }
}

/// Physical pixels per epx for a window, letterboxing nothing: the smaller of the two ratios. The text engine goes by the
/// last one ([`last_scale`]), so a window in any other unit is for [`ratio`].
pub fn scale_for(window_px: (f32, f32), platform: &Platform) -> f32 {
    let scale = ratio(window_px, platform);
    LAST_SCALE.with(|last| last.set(scale));
    scale
}

/// How often the platform's canvas fits into a window, in whatever unit the window has.
pub fn ratio(window: (f32, f32), platform: &Platform) -> f32 {
    (window.0 / platform.width)
        .min(window.1 / platform.height)
        .max(0.1)
}

thread_local! {
    static LAST_SCALE: std::cell::Cell<f32> = const { std::cell::Cell::new(1.0) };
}

/// The physical pixels per epx of the page last laid out on this thread (one page at a time, on the UI thread): the
/// text engine turns pixel sizes back into epx with it.
pub fn last_scale() -> f32 {
    LAST_SCALE.with(std::cell::Cell::get)
}

/// Inter's optical size for a font size in epx: the size in points (0.75 x epx), as Windows itself chooses it, within
/// the axis' 14-32.
pub fn optical_size(size_epx: f32) -> f32 {
    (size_epx * 0.75).clamp(14.0, 32.0)
}

/// ui-tokens.yaml `derived.label.box_lift` on Xbox (Inter's cap height and x-height at the body size): how far a
/// label is raised for its optical centre.
const LABEL_BOX_LIFT: f32 = 0.544_921_9;

/// Colours, as 0xAARRGGBB (ui-tokens.yaml `colors`).
pub mod color {
    pub const PAGE: u32 = 0xFF0C_0D10;
    /// Text on artwork's shadow (colors.artwork_text_shadow): black at this opacity.
    pub const ARTWORK_SHADOW: u32 = 0xFF00_0000;
    pub const ARTWORK_SHADOW_ALPHA: f32 = 0.45;
    pub const PRIMARY: u32 = 0xFFFF_FFFF;
    pub const SECONDARY: u32 = 0xFFD6_D6D6;
    pub const QUATERNARY: u32 = 0xFF8A_8E96;
    /// §2.2 Destructive on a dark surface (a failed action's message).
    pub const DESTRUCTIVE: u32 = 0xFFFF_6B78;
    pub const PANEL: u32 = 0xFF1C_1E23;
    pub const BAR_PILL: u32 = 0xFF2A_2C31;
    /// The accent until the host gives the viewer's (Settings › Appearance › Accent colour, or high contrast's
    /// system colour): Silo's default preset. Pages draw with [`super::Accent`], never this directly.
    pub const ACCENT_FALLBACK: u32 = 0xFFE3_B54B;
    /// The part of a card's progress bar not yet watched: white 30 %.
    pub const TRACK: u32 = 0x4DFF_FFFF;
    /// Quiet text straight on the page, as white over it: card titles at rest are the white text's surface at this
    /// opacity, so focus needs no second surface.
    pub const TERTIARY_OPACITY: f32 = 0.78;
    /// A text field at rest: white 6 %; with focus it is white, with these inks.
    pub const FIELD: u32 = 0x0FFF_FFFF;
    pub const FIELD_INK: u32 = 0xFF11_1111;
    pub const FIELD_HINT: u32 = 0xFF6B_6F77;
    /// Selected text's ground in a focused field: the accent at 40 %.
    pub const SELECTION: u32 = 0x662B_B3E8;
    /// Buttons (colors.fill): at rest white 6 %; Play and focus white, with its ink.
    pub const FILL_REST: u32 = 0x0FFF_FFFF;
    pub const FILL_FOCUSED: u32 = 0xFFFF_FFFF;
    pub const FILL_FOCUSED_TEXT: u32 = 0xFF11_1111;
    /// Resume's watched share inside the white button (colors.progress_tint).
    pub const PROGRESS_TINT: u32 = 0xFFC9_CCD2;
    /// Resume's time left on the white button: the approved render's ink (ui-layout-gen.py `info`).
    pub const TIME_LEFT: u32 = 0xFF55_5555;
    pub const FOCUS_RING: u32 = 0xFFFF_FFFF;
    pub const SCRIM_MIDDLE: f32 = 0.60;
    pub const SCRIM_ROW: f32 = 0.85;

    /// Dark ink on a light solid colour (ui-tokens accent ink / swatch ink).
    pub const INK_DARK: u32 = 0xFF14_1417;

    /// Swatch ink (ui-tokens accent table, 12-17): white or #141417, whichever contrasts more with `ground` itself
    /// (an opaque colour), for the check and reset icon on a colour swatch.
    pub fn swatch_ink(ground: u32) -> u32 {
        if contrast(PRIMARY, ground) >= contrast(INK_DARK, ground) {
            PRIMARY
        } else {
            INK_DARK
        }
    }

    /// WCAG contrast ratio of two opaque colours.
    pub fn contrast(a: u32, b: u32) -> f32 {
        let (x, y) = (luminance(a), luminance(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    /// WCAG relative luminance of an opaque 0xAARRGGBB colour.
    pub fn luminance(argb: u32) -> f32 {
        let channel = |shift: u32| {
            let c = ((argb >> shift) & 0xFF) as f32 / 255.0;
            if c <= 0.040_45 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
    }

    /// `color` at `alpha` (0 to 1).
    pub fn with_alpha(color: u32, alpha: f32) -> u32 {
        let alpha = (alpha.clamp(0.0, 1.0) * 255.0).round() as u32;
        (color & 0x00FF_FFFF) | (alpha << 24)
    }
}

/// Times in milliseconds (behavior-spec §11).
pub mod timing {
    /// TM-1: focus visual change.
    pub const FOCUS: u64 = 120;
    /// TM-2: rail and page scroll, ease-out cubic.
    pub const SCROLL: u64 = 250;
    /// TM-3: held-direction pace.
    pub const HOLD_PACE: u64 = 250;
    /// TM-5: focus rest before the hero changes.
    pub const HERO_DWELL: u64 = 150;
    /// TM-13: top bar rest to focused.
    pub const BAR: u64 = 150;
    /// Backdrop crossfade (today's Bale, MaskedArt.Fade).
    pub const BACKDROP: u64 = 500;
    /// TM-18: wait for a slow logo on Detail before the title shows as text.
    pub const LOGO_WAIT: u64 = 700;
}

/// The accent a page draws with: the host's colour once it has sent one, [`color::ACCENT_FALLBACK`] before.
#[derive(Debug)]
pub struct Accent(std::cell::Cell<u32>);

impl Default for Accent {
    fn default() -> Self {
        Self(std::cell::Cell::new(color::ACCENT_FALLBACK))
    }
}

impl Accent {
    pub fn get(&self) -> u32 {
        self.0.get()
    }

    /// Takes the host's accent (made opaque: an accent is never see-through); true when it changed, so the page
    /// repaints what uses it.
    pub fn set(&self, argb: u32) -> bool {
        let argb = argb | 0xFF00_0000;
        self.0.replace(argb) != argb
    }
}

/// Top of a card's progress bar: `card_progress.inset` is the same on the card's
/// sides and its bottom, measured to the bar's outer edge (spec decisions #22).
pub fn progress_bar_top(card_height: f32, inset: f32, bar: f32) -> f32 {
    card_height - inset - bar
}

/// A drop shadow: its colour (0xRRGGBB, alpha ignored), opacity, blur and downward offset, in pixels where it is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shade {
    pub color: u32,
    pub opacity: f32,
    pub blur: f32,
    pub y: f32,
}

/// The floating-surface shadow of a dialog and of every menu, in epx (ui-tokens `shadow`).
pub const FLOATING_SHADE: Shade = Shade {
    color: 0xFF00_0000,
    opacity: 0.50,
    blur: 40.0,
    y: 12.0,
};

#[cfg(test)]
mod spec_tests;

#[cfg(test)]
mod tests {
    #[test]
    fn swatch_ink_follows_the_swatch_itself() {
        use super::color::{INK_DARK, PRIMARY, swatch_ink};
        // Light presets and Tailwind 400s take the dark ink; dark ones keep white.
        for light in [
            0xFFF5_9E0B,
            0xFFFA_CC15,
            0xFFA3_E635,
            0xFF0E_A5E9,
            0xFF10_B981,
        ] {
            assert_eq!(swatch_ink(light), INK_DARK, "{light:08X}");
        }
        for dark in [0xFF4F_46E5, 0xFF25_63EB, 0xFF64_748B, 0xFF7C_3AED] {
            assert_eq!(swatch_ink(dark), PRIMARY, "{dark:08X}");
        }
    }

    #[test]
    fn detail_tokens_match_the_xbox_snapshot() {
        let l = super::Layout::new(super::XBOX);
        // ui-tokens.xbox.json: art.cast_height 92, cast_left_offset 0; B.1 buttons 250.5–290.5.
        assert_eq!(
            (l.cast.width, l.cast.height, l.cast.left),
            (92.0, 92.0, l.poster.left)
        );
        assert_eq!((l.cast.pitch, l.cast.radius), (l.poster.pitch, 46.0));
        assert_eq!((l.buttons.top, l.buttons.bottom), (250.5, 290.5));
        assert_eq!(
            (l.button_icon, l.button_pad, l.label_lift),
            (12.0, 16.0, 0.5)
        );
    }

    #[test]
    fn the_artwork_text_shadow_is_one_layer_from_the_tokens() {
        let l = super::Layout::new(super::XBOX);
        // u = 2 epx on Xbox: 0.5u down, 1.5u blur, snapped.
        assert_eq!((l.artwork_shadow_y, l.artwork_shadow_blur), (1.0, 3.0));
        assert_eq!(super::color::ARTWORK_SHADOW_ALPHA, 0.45);
    }

    #[test]
    fn the_hosts_accent_flows_through_and_only_a_change_repaints() {
        let accent = super::Accent::default();
        assert_eq!(accent.get(), super::color::ACCENT_FALLBACK);
        assert!(accent.set(0xFFE8_5D2B));
        assert_eq!(accent.get(), 0xFFE8_5D2B);
        assert!(!accent.set(0xFFE8_5D2B));
        // Opaque whatever alpha came.
        assert!(accent.set(0x0012_3456));
        assert_eq!(accent.get(), 0xFF12_3456);
    }

    use super::*;

    #[test]
    fn scrims_meet_the_page_at_both_picture_edges() {
        let [horizontal, vertical] = Layout::new(XBOX).backdrop.scrims();
        assert_eq!(horizontal[0], (0.0, color::PAGE));
        assert_eq!(
            horizontal[1],
            (213.0 / 693.0, color::with_alpha(color::PAGE, 0.60))
        );
        assert_eq!(
            horizontal[2],
            (426.0 / 693.0, color::with_alpha(color::PAGE, 0.0))
        );
        assert_eq!(
            vertical[0],
            (218.5 / 378.5, color::with_alpha(color::PAGE, 0.0))
        );
        assert_eq!(
            vertical[1],
            (314.5 / 378.5, color::with_alpha(color::PAGE, 0.85))
        );
        assert_eq!(vertical[2], (1.0, color::PAGE));
    }

    #[test]
    fn xbox_matches_the_committed_tokens() {
        let l = Layout::new(XBOX);
        assert_eq!((l.content_left, l.content_right), (54.0, 906.0));
        assert_eq!((l.poster.count, l.poster.width), (8, 92.5));
        assert_eq!((l.poster.height, l.poster.pitch), (138.5, 108.5));
        assert_eq!((l.wide.count, l.wide.width), (4, 201.0));
        assert_eq!((l.wide.height, l.wide.pitch), (113.0, 217.0));
        assert_eq!((l.poster.left, l.wide.left), (54.0, 54.0));
        assert_eq!((l.poster.radius, l.wide.radius), (6.0, 12.0));
        assert_eq!(l.heading_to_art, 36.0);
        assert_eq!(l.first_row_line, 314.5);
        assert_eq!((l.logo.top, l.logo.bottom), (72.5, 138.5));
        assert_eq!((l.metadata.top, l.metadata.bottom), (154.5, 170.5));
        assert_eq!((l.synopsis.top, l.synopsis.bottom), (178.5, 210.5));
        assert_eq!((l.details.top, l.details.bottom), (218.5, 234.5));
        assert_eq!((l.synopsis_width, l.logo_width), (426.0, 340.5));
        assert_eq!((l.backdrop.left, l.backdrop.width), (267.0, 693.0));
        assert_eq!((l.backdrop.height, l.backdrop.clear_y), (378.5, 218.5));
        assert_eq!((l.backdrop.middle_x, l.backdrop.clear_x), (480.0, 693.0));
        assert_eq!(l.row_height(&l.poster), 198.5);
        assert_eq!(l.row_height(&l.wide), 173.0);
        assert_eq!(l.progress_height, 3.0);
        assert_eq!(l.top_bar_mark_height, 1.5);
    }

    #[test]
    fn scale_follows_the_window() {
        assert_eq!(scale_for((1920.0, 1080.0), &XBOX), 2.0);
        assert_eq!(scale_for((3840.0, 2160.0), &XBOX), 4.0);
        assert_eq!(scale_for((1920.0, 1200.0), &XBOX), 2.0);
        // A notice is laid out in epx: the texts drawn after it keep the optical size of the screen.
        assert_eq!(ratio((960.0, 540.0), &XBOX), 1.0);
        assert_eq!(last_scale(), 2.0);
    }

    #[test]
    fn alpha_replaces_the_top_byte() {
        assert_eq!(color::with_alpha(0xFF0C_0D10, 0.0), 0x000C_0D10);
        assert_eq!(color::with_alpha(0x000C_0D10, 1.0), 0xFF0C_0D10);
    }

    #[test]
    fn the_progress_bar_sits_one_inset_above_the_bottom_like_its_sides() {
        let (height, inset, bar) = (200.0, 16.0, 6.0);
        let top = super::progress_bar_top(height, inset, bar);
        assert_eq!(height - (top + bar), inset);
    }
}
