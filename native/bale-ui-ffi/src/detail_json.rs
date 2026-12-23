//! JSON parsers for the title page's rows. Plain Rust, tested on Linux.

use serde_json::Value;
use ui::card::Mark;
use ui::detail_page::SeasonTab;

/// What `card` of the row `section` carries on its picture (ui-components.md "Watched mark", "Play sign"): every card of
/// a row with `play_sign` that sign, a watched episode (a card with a `season`) the check.
pub fn card_mark(section: &Value, card: &Value) -> Option<Mark> {
    let flag = |value: &Value, key: &str| value.get(key).and_then(Value::as_bool) == Some(true);
    if flag(section, "play_sign") {
        Some(Mark::Play)
    } else if card.get("season").is_some_and(Value::is_u64) && flag(card, "watched") {
        Some(Mark::Watched)
    } else {
        None
    }
}

/// A season tab. A host that has no `accessible_count` means the count on the tab.
pub fn season_tab(tab: &Value) -> Option<SeasonTab> {
    let text = |key: &str| tab.get(key).and_then(Value::as_str);
    let count = text("count").unwrap_or_default();
    Some(SeasonTab {
        name: text("name")?.to_owned(),
        count: count.to_owned(),
        accessible_count: text("accessible_count").unwrap_or(count).to_owned(),
        watched: tab.get("watched").and_then(Value::as_f64).unwrap_or(0.0) as f32,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_watched_episode_gets_the_check_and_no_other_card_does() {
        let mark = |card: Value| card_mark(&json!({"shape": "wide", "cards": []}), &card);
        assert_eq!(
            mark(json!({"season": 0, "watched": true})),
            Some(Mark::Watched)
        );
        assert_eq!(mark(json!({"season": 0, "watched": false})), None);
        assert_eq!(mark(json!({"season": 3})), None);
        // No episode: a poster has its own corner, and a wide card elsewhere none.
        assert_eq!(mark(json!({"watched": true})), None);
    }

    #[test]
    fn a_season_tab_shows_the_short_count_and_names_the_whole_one() {
        let json = json!({"name": "Season 11", "count": "4 left", "accessible_count": "4 episodes left", "watched": 0.5});
        let tab = season_tab(&json).unwrap();
        assert_eq!((tab.count.as_str(), tab.watched), ("4 left", 0.5));
        assert_eq!(tab.accessible_name(), "Season 11, 4 episodes left");
        // An older host, and a season without a count.
        let old = season_tab(&json!({"name": "Season 1", "count": "4 left"})).unwrap();
        assert_eq!(old.accessible_name(), "Season 1, 4 left");
        assert_eq!(season_tab(&json!({"count": "4 left"})), None);
    }

    #[test]
    fn every_card_of_a_row_with_the_play_sign_gets_it() {
        let mark = |sign: Value| {
            let section = json!({"shape": "wide", "play_sign": sign});
            card_mark(&section, &json!({"id": "t", "picture": null}))
        };
        assert_eq!(mark(json!(true)), Some(Mark::Play));
        assert_eq!(mark(json!(false)), None);
        assert_eq!(mark(json!(null)), None);
    }
}
