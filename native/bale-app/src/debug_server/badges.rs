//! `overlays`: where the look of the cards' badges comes from, and what a badge measures on the two shapes of card.

use bale_core::card_overlay::CardOverlayPreferencesData;
use bale_core::catalog::badges::Badges;
use bale_core::dotnet::format_fixed;
use ui::layout::{Layout, XBOX};

use super::Around;
use super::answer::Answer;
use super::request::Query;

/// The badges that the pages draw their cards with.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    /// None: not read yet.
    pub preferences: Option<CardOverlayPreferencesData>,
    /// Physical pixels to an epx.
    pub scale: f64,
}

pub fn answer(query: &Query, around: &impl Around) -> Answer {
    if !query.is_empty() {
        return Answer::bad("usage: GET /overlays\n");
    }
    around.on_stage(|stage| Answer::ok(describe(&stage.badges())))
}

fn describe(look: &Look) -> String {
    let Some(preferences) = &look.preferences else {
        return "overlays source=pending\n".to_owned();
    };
    let layout = Layout::new(XBOX);
    let poster = f64::from(layout.poster.width);
    let size = |shape: &str, width: f64, is_wide: bool| {
        size(preferences, shape, width, is_wide, poster, look.scale)
    };
    format!(
        "overlays source={} enabled={} preset={}\ndocument={}\n{}{}",
        preferences.source,
        if preferences.enabled { "True" } else { "False" },
        format!("{:?}", preferences.preset).to_lowercase(),
        preferences.source_document.as_deref().unwrap_or("null"),
        size("poster", poster, false),
        size("wide", f64::from(layout.wide.width), true)
    )
}

fn size(
    preferences: &CardOverlayPreferencesData,
    shape: &str,
    width: f64,
    is_wide: bool,
    poster_width: f64,
    scale: f64,
) -> String {
    let badges = Badges::new(preferences);
    let measured = badges.metrics(width, is_wide, poster_width, scale);
    let style = badges.style(&measured);
    let short = |value: f64| shortened(value, 2);
    format!(
        "{shape} width={} scale={} font={font} weight={} tracking={} line={font} height={} pad={}x{} border={} gap={} inset={} \
         radius={}\n",
        short(width),
        shortened(measured.scale, 4),
        measured.weight,
        shortened(f64::from(measured.tracking) / 1000.0, 3),
        short(style.height),
        short(measured.padding_inline),
        short(measured.padding_block),
        short(measured.border),
        short(measured.stack_gap),
        short(style.inset),
        short(measured.radius),
        font = short(measured.font_size),
    )
}

/// With at most this many decimals, and no zeros at their end.
fn shortened(value: f64, decimals: usize) -> String {
    let text = format_fixed(value, decimals);
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}
