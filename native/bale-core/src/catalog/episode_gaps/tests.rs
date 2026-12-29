use serde_json::{Value, json};

use super::*;
use crate::catalog::episodes::episodes;

fn read(items: Value) -> wire::Episodes {
    wire::read(json!({ "items": items }).to_string().as_bytes()).unwrap()
}

fn gaps(items: Value) -> Vec<Arc<EpisodeGap>> {
    let gaps = episode_gaps(read(items), &Resolver::new("https://s"));
    gaps.into_iter().map(Arc::new).collect()
}

fn gap(number: i64, air_date: &str) -> Value {
    json!({ "content_id": format!("g{number}"), "episode_number": number, "title": format!("T{number}"),
        "air_date": air_date })
}

fn date(text: &str) -> Date {
    serde_json::from_value(json!(text)).unwrap()
}

fn on(today: &str) -> GapView {
    GapView {
        today: Some(date(today)),
        ..GapView::default()
    }
}

/// The cards by their ids, for these episodes "e3" or, for a file with two, "e3-4".
fn cards(view: &GapView, here: &[(i64, i64)], gaps: &[Arc<EpisodeGap>]) -> String {
    let here = here.iter().map(|&(first, last)| {
        json!({ "content_id": format!("e{first}"), "episode_number": first, "episode_number_end": last })
    });
    let answer = read(Value::Array(here.collect()));
    let here = episodes(answer, 1, &Resolver::new("https://s"));
    let here: Vec<Arc<Episode>> = here.into_iter().map(Arc::new).collect();
    let cards = view.cards(&here, gaps);
    let ids: Vec<String> = cards.iter().map(RailCard::id).collect();
    ids.join(" ")
}

#[test]
fn a_gap_needs_an_id_a_number_and_a_date_and_counts_once() {
    let listed = json!([
        gap(4, "2027-01-08"),
        gap(3, "2027-01-01"),
        gap(3, "2027-01-02"),
        { "content_id": "undated", "episode_number": 5 },
        { "content_id": "unnumbered", "air_date": "2027-01-01" },
        { "episode_number": 6, "air_date": "2027-01-01" },
        null,
    ]);
    let gaps = gaps(listed);
    let known: Vec<_> = gaps
        .iter()
        .map(|gap| (&*gap.content_id, gap.air_date))
        .collect();
    assert_eq!(
        known,
        [("g3", date("2027-01-01")), ("g4", date("2027-01-08"))]
    );
}

#[test]
fn only_an_episodes_own_still_is_its_still() {
    let still = |own: Value| {
        let mut item = gap(1, "2027-01-01");
        item["still_url"] = json!("/x.webp");
        item["still_is_episode_still"] = own;
        gaps(json!([item]))[0].still_url.is_some()
    };
    assert!(still(json!(true)) && still(Value::Null));
    assert!(!still(json!(false)));
}

#[test]
fn gaps_stand_among_the_episodes_by_number() {
    let gaps = gaps(json!([
        gap(1, "2026-10-01"),
        gap(3, "2026-10-15"),
        gap(6, "2026-12-25"),
        gap(7, "2027-01-01"),
    ]));
    let view = on("2026-12-25");
    assert_eq!(cards(&view, &[(2, 2), (4, 5)], &gaps), "g1 e2 g3 e4 g6 g7");
    // A file has come since: also one that plays several.
    assert_eq!(cards(&view, &[(1, 1), (2, 6)], &gaps), "e1 e2 g7");
    // Before the first drawing the page doesn't know the date.
    assert_eq!(cards(&GapView::default(), &[(2, 2)], &gaps), "e2");
}

#[test]
fn more_than_three_missing_in_a_row_are_one_card_until_the_viewer_opens_it() {
    let aired = |numbers: std::ops::RangeInclusive<i64>| -> Vec<Value> {
        numbers.map(|number| gap(number, "2026-10-01")).collect()
    };
    let mut view = on("2026-12-25");
    let three = gaps(Value::Array(aired(2..=4)));
    assert_eq!(cards(&view, &[(1, 1)], &three), "e1 g2 g3 g4");
    let six = gaps(Value::Array(aired(2..=7)));
    assert_eq!(cards(&view, &[(1, 1)], &six), "e1 missing:g2");
    // An episode between them parts them, and so does an upcoming one after them.
    assert_eq!(cards(&view, &[(4, 4)], &six), "g2 g3 e4 g5 g6 g7");
    let mut with_next = aired(2..=5);
    with_next.push(gap(6, "2027-01-01"));
    let with_next = gaps(Value::Array(with_next));
    assert_eq!(cards(&view, &[(1, 1)], &with_next), "e1 missing:g2 g6");
    // Once that has aired it is missing too.
    assert_eq!(
        cards(&on("2027-01-02"), &[(1, 1)], &with_next),
        "e1 missing:g2"
    );

    view.show_loose(["g2", "g3"].into_iter());
    assert_eq!(cards(&view, &[(1, 1)], &with_next), "e1 g2 g3 g4 g5 g6");
}

#[test]
fn a_card_says_when_its_episode_airs() {
    let today = date("2026-12-25");
    let words = |air_date: &str| {
        let gap = &gaps(json!([gap(5, air_date)]))[0];
        let words = gap.words(today);
        assert_eq!(words.caption, "5  T5");
        (words.heading, words.date, words.spoken, gap.facts(today))
    };
    let of = |parts: [&str; 4]| {
        let [heading, date, spoken, facts] = parts.map(str::to_owned);
        (heading, date, spoken, facts)
    };
    assert_eq!(
        words("2026-12-25"),
        of([
            "Today",
            "Fri, Dec 25",
            "5. T5, airs December 25, 2026",
            "Airs Dec 25, 2026 · Today"
        ])
    );
    assert_eq!(
        words("2026-12-26"),
        of([
            "Tomorrow",
            "Sat, Dec 26",
            "5. T5, airs December 26, 2026",
            "Airs Dec 26, 2026 · Tomorrow"
        ])
    );
    assert_eq!(
        words("2027-01-01"),
        of([
            "In 7 days",
            "Fri, Jan 1",
            "5. T5, airs January 1, 2027",
            "Airs Jan 1, 2027 · In 7 days"
        ])
    );
    // Its day alone would be this year's.
    assert_eq!(words("2027-12-24").1, "Fri, Dec 24");
    assert_eq!(words("2027-12-25").1, "Sat, Dec 25, 2027");
    assert_eq!(
        words("2024-10-04"),
        of([
            "Missing",
            "Aired Oct 4, 2024",
            "5. T5, missing, aired October 4, 2024",
            "Aired Oct 4, 2024 · Missing"
        ])
    );
}

#[test]
fn a_run_says_how_many_are_missing_and_from_when() {
    let words = |dates: &[(i64, &str)]| {
        let gaps = gaps(
            dates
                .iter()
                .map(|&(number, date)| gap(number, date))
                .collect(),
        );
        let run: Vec<&EpisodeGap> = gaps.iter().map(|gap| &**gap).collect();
        run_words(&run, &Grouping::default())
    };
    let run = words(&[(4, "2024-10-18"), (5, "2024-10-25"), (7, "2024-11-22")]);
    assert_eq!(run.heading, "3 missing");
    assert_eq!(run.date, "Oct 18 – Nov 22, 2024");
    assert_eq!(run.caption, "4–7  Show all");
    assert_eq!(run.spoken, "3 missing episodes, 4 to 7, show all");
    // They need not have aired in their order.
    let around_new_year = words(&[(1, "2025-01-03"), (2, "2024-12-20")]);
    assert_eq!(around_new_year.date, "Dec 20, 2024 – Jan 3, 2025");
    let one_day = words(&[(1, "2025-01-03"), (2, "2025-01-03")]);
    assert_eq!(one_day.date, "Jan 3, 2025");
}
