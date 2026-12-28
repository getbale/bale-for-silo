//! The accent of whoever is here, as the settings name it and as it is drawn (UI spec §2.2, B.2.8): the profile's own, else its
//! server's, else Bale's.

use crate::layout_helpers::{
    ACCENT_DEFAULT, accent_backdrop_from_server_color, accent_from_server_color,
    accent_parse_utf16, accent_text_from_server_color,
};

/// The ways an accent is drawn, as ARGB.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AccentColours {
    /// For what isn't text: 3:1 against every surface.
    pub mark: u32,
    pub text: u32,
    /// What the gradient behind the pages is made of.
    pub backdrop: u32,
}

/// The accent that counts, as `#RRGGBB`. What isn't a colour is as if it had never been chosen.
pub fn accent_of(own: Option<&str>, server: Option<&str>) -> String {
    let own = own.and_then(normal_accent);
    own.or_else(|| server.and_then(normal_accent))
        .unwrap_or_else(|| name(ACCENT_DEFAULT))
}

/// `#RGB` or `#RRGGBB` in the form that is stored. None: it is no colour.
pub fn normal_accent(colour: &str) -> Option<String> {
    let units: Vec<u16> = colour.encode_utf16().collect();
    accent_parse_utf16(&units).map(name)
}

fn name(argb: u32) -> String {
    format!("#{:06X}", argb & 0xFF_FFFF)
}

/// How an accent is drawn.
pub fn accent_colours(accent: &str) -> AccentColours {
    let units: Vec<u16> = accent.encode_utf16().collect();
    AccentColours {
        mark: accent_from_server_color(Some(&units)),
        text: accent_text_from_server_color(Some(&units)),
        backdrop: accent_backdrop_from_server_color(Some(&units)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_profiles_own_accent_wins_then_the_servers_then_bales() {
        assert_eq!(accent_of(Some("#abc"), Some("#010203")), "#AABBCC");
        assert_eq!(accent_of(None, Some("#010203")), "#010203");
        assert_eq!(accent_of(Some("invalid"), Some("#abc")), "#AABBCC");
        for server in [None, Some("invalid"), Some("")] {
            assert_eq!(accent_of(None, server), "#E3B54B");
        }
    }

    #[test]
    fn each_way_to_draw_it_is_its_own_colour() {
        let units: Vec<u16> = "#112233".encode_utf16().collect();
        let colours = accent_colours("#112233");
        assert_eq!(colours.mark, accent_from_server_color(Some(&units)));
        assert_eq!(colours.text, accent_text_from_server_color(Some(&units)));
        assert_eq!(
            colours.backdrop,
            accent_backdrop_from_server_color(Some(&units))
        );
        assert!(colours.mark != colours.text && colours.text != colours.backdrop);
    }
}
