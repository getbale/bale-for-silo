//! The console's own caption settings (Settings › Accessibility › Closed captions; Windows' `ClosedCaptionProperties`), as
//! Windows says them: Settings › Subtitles › Use Device Settings draws subtitles in them, as Android TV follows the system's
//! captioning style. None, or `Default`: the system leaves it to the app.

use serde::Serialize;

/// The C# side of the player reads it too (`SystemCaptionStyle`).
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct SystemCaptions {
    /// #rrggbb, like `background_color`.
    pub font_color: Option<String>,
    /// Per cent, like `background_opacity`.
    pub font_opacity: Option<i32>,
    /// 0.5, 1, 1.5 or 2; None is as large as 1.
    pub font_scale: Option<f64>,
    pub font: SystemFont,
    pub edge: CaptionEdge,
    pub background_color: Option<String>,
    pub background_opacity: Option<i32>,
}

/// In the order of Windows' `ClosedCaptionStyle`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SystemFont {
    #[default]
    Default,
    MonospacedWithSerifs,
    ProportionalWithSerifs,
    MonospacedWithoutSerifs,
    ProportionalWithoutSerifs,
    Casual,
    Cursive,
    SmallCapitals,
}

/// In the order of Windows' `ClosedCaptionEdgeEffect`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CaptionEdge {
    #[default]
    Default,
    None,
    Raised,
    Depressed,
    Uniform,
    DropShadow,
}

/// What `ClosedCaptionProperties` says: its enumerations by their numbers, colours as red, green and blue.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CaptionProperties {
    pub font_color: i32,
    pub computed_font_color: [u8; 3],
    pub font_opacity: i32,
    pub font_size: i32,
    pub font_style: i32,
    pub font_effect: i32,
    pub background_color: i32,
    pub computed_background_color: [u8; 3],
    pub background_opacity: i32,
}

impl From<CaptionProperties> for SystemCaptions {
    /// A number that Bale doesn't know is as if it had been left to the app.
    fn from(says: CaptionProperties) -> Self {
        use {CaptionEdge as Edge, SystemFont as Font};
        const FONTS: [Font; 8] = [
            Font::Default,
            Font::MonospacedWithSerifs,
            Font::ProportionalWithSerifs,
            Font::MonospacedWithoutSerifs,
            Font::ProportionalWithoutSerifs,
            Font::Casual,
            Font::Cursive,
            Font::SmallCapitals,
        ];
        const EDGES: [Edge; 6] = [
            Edge::Default,
            Edge::None,
            Edge::Raised,
            Edge::Depressed,
            Edge::Uniform,
            Edge::DropShadow,
        ];
        Self {
            font_color: colour(says.font_color, says.computed_font_color),
            font_opacity: numbered(
                &[None, Some(100), Some(75), Some(25), Some(0)],
                says.font_opacity,
            ),
            font_scale: numbered(
                &[None, Some(0.5), Some(1.0), Some(1.5), Some(2.0)],
                says.font_size,
            ),
            font: numbered(&FONTS, says.font_style),
            edge: numbered(&EDGES, says.font_effect),
            background_color: colour(says.background_color, says.computed_background_color),
            background_opacity: numbered(
                &[None, Some(100), Some(75), Some(25), Some(0)],
                says.background_opacity,
            ),
        }
    }
}

fn numbered<T: Copy + Default>(values: &[T], number: i32) -> T {
    let index = usize::try_from(number).ok();
    let value = index.and_then(|index| values.get(index));
    value.copied().unwrap_or_default()
}

/// 0 is `ClosedCaptionColor.Default`.
fn colour(chosen: i32, [red, green, blue]: [u8; 3]) -> Option<String> {
    (chosen != 0).then(|| format!("#{red:02x}{green:02x}{blue:02x}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_system_leaves_to_the_app_is_nothing() {
        let says = CaptionProperties {
            computed_font_color: [255; 3],
            ..CaptionProperties::default()
        };
        assert_eq!(SystemCaptions::from(says), SystemCaptions::default());
    }

    #[test]
    fn each_number_is_what_windows_means_by_it() {
        let of = |number| {
            SystemCaptions::from(CaptionProperties {
                font_color: 1,
                computed_font_color: [0xFF, 0xA0, 0],
                font_opacity: number,
                font_size: number,
                font_style: number,
                font_effect: number,
                background_color: 2,
                computed_background_color: [0, 1, 0x1F],
                background_opacity: number,
            })
        };
        let colours = (Some("#ffa000".to_owned()), Some("#00011f".to_owned()));
        let captions = of(1);
        assert_eq!((captions.font_color, captions.background_color), colours);
        let percent = [Some(100), Some(75), Some(25), Some(0), None];
        let numbers = [1, 2, 3, 4, 5];
        assert_eq!(numbers.map(|number| of(number).font_opacity), percent);
        assert_eq!(numbers.map(|number| of(number).background_opacity), percent);
        let scales = numbers.map(|number| of(number).font_scale);
        assert_eq!(scales, [Some(0.5), Some(1.0), Some(1.5), Some(2.0), None]);
        use {CaptionEdge as Edge, SystemFont as Font};
        assert_eq!(
            [1, 2, 3, 4, 5, 6, 7, 8, -1].map(|number| of(number).font),
            [
                Font::MonospacedWithSerifs,
                Font::ProportionalWithSerifs,
                Font::MonospacedWithoutSerifs,
                Font::ProportionalWithoutSerifs,
                Font::Casual,
                Font::Cursive,
                Font::SmallCapitals,
                Font::Default,
                Font::Default,
            ]
        );
        assert_eq!(
            [1, 2, 3, 4, 5, 6].map(|number| of(number).edge),
            [
                Edge::None,
                Edge::Raised,
                Edge::Depressed,
                Edge::Uniform,
                Edge::DropShadow,
                Edge::Default,
            ]
        );
    }
}
