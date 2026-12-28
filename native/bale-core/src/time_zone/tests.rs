//! .NET 11 gave these offsets and midnights under Windows, for the rules that its registry has here.

use std::fmt::Write;

use serde::Deserialize;

use super::*;

#[derive(Deserialize)]
struct Sample {
    name: String,
    /// A `TZI`, in hexadecimal.
    rule: String,
    years: Option<SampleYears>,
    dotnet: Expected,
}

#[derive(Deserialize)]
struct SampleYears {
    first: i32,
    last: i32,
    rules: Vec<Option<String>>,
}

#[derive(Deserialize)]
struct Expected {
    offsets_2000_to_2029: Vec<(i64, i64)>,
    /// Over the seconds and minutes of all offsets, and over the seconds of all midnights from 1900 to 2100.
    offsets_hash: String,
    midnights_hash: String,
}

/// FNV-1a over whole numbers.
fn hash(numbers: impl Iterator<Item = i64>) -> String {
    let step = |hash: u64, number: i64| (hash ^ number as u64).wrapping_mul(0x100_0000_01b3);
    numbers.fold(0xcbf2_9ce4_8422_2325, step).to_string()
}

fn rule(hexadecimal: &str) -> ZoneRule {
    let digits = hexadecimal.as_bytes().chunks(2);
    let bytes: Vec<u8> = digits
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect();
    ZoneRule::read(&bytes).unwrap()
}

/// A registry with these zones.
struct Zones(Vec<(String, ZoneEntry)>);

impl Registry for Zones {
    fn zones(&self) -> Vec<String> {
        self.0.iter().map(|(name, _)| name.clone()).collect()
    }

    fn zone(&self, name: &str) -> Option<ZoneEntry> {
        let zone = self.0.iter().find(|(known, _)| known == name);
        zone.map(|(_, entry)| entry.clone())
    }
}

fn samples() -> Vec<Sample> {
    serde_json::from_str(include_str!("../../tests/fixtures/time-zones.json")).unwrap()
}

fn entry(sample: &Sample) -> ZoneEntry {
    let years = sample.years.as_ref().map(|years| YearRules {
        first: Some(years.first),
        last: Some(years.last),
        rules: years
            .rules
            .iter()
            .map(|year| year.as_deref().map(rule))
            .collect(),
    });
    ZoneEntry {
        rule: Some(rule(&sample.rule)),
        standard_name: sample.name.clone(),
        years,
    }
}

fn registry() -> Zones {
    let zones = samples();
    Zones(
        zones
            .iter()
            .map(|zone| (zone.name.clone(), entry(zone)))
            .collect(),
    )
}

/// What Windows says of a zone in the registry. It has the rule of this year then, here the zone's usual one.
fn windows(name: &str) -> LocalZone {
    let entry = registry().zone(name).unwrap();
    LocalZone {
        key: name.to_owned(),
        is_fixed: false,
        standard_name: entry.standard_name,
        rule: entry.rule.unwrap(),
    }
}

fn local(zone: &LocalZone) -> TimeZone {
    TimeZone::local(Some(zone), &registry())
}

const BERLIN: &str = "Central Europe Standard Time";
/// 2026-01-15 and 2026-07-15, in Unix milliseconds.
const WINTER: i64 = 1_768_435_200_000;
const SUMMER: i64 = 1_784_073_600_000;

#[test]
fn offsets_and_midnights_are_as_they_were() {
    let registry = registry();
    let mut wrong = String::new();
    for Sample { name, dotnet, .. } in samples() {
        let zone = TimeZone::find(&name, &registry).unwrap();
        assert_eq!(zone.id, name);
        let offsets = zone.offsets();
        let offsets = offsets.list();
        let years = 946_684_800..1_893_456_000;
        let recent: Vec<_> = offsets
            .iter()
            .filter(|(from, _)| years.contains(from))
            .copied()
            .collect();
        assert_eq!(recent, dotnet.offsets_2000_to_2029, "{name}");
        if hash(offsets.iter().flat_map(|(from, minutes)| [*from, *minutes])) != dotnet.offsets_hash
        {
            writeln!(wrong, "{name}: offsets").unwrap();
        }
        let midnights = (FIRST_DAY.days()..=LAST_DAY.days()).map(|day| zone.midnight(day) / SECOND);
        if hash(midnights) != dotnet.midnights_hash {
            writeln!(wrong, "{name}: midnights").unwrap();
        }
    }
    assert_eq!(wrong, "");
}

/// The offsets are looked for a week at a time. Hour by hour finds the same changes.
#[test]
fn a_week_at_a_time_misses_no_change() {
    let hour = 60 * MINUTE;
    for name in [
        "Morocco Standard Time",
        "Samoa Standard Time",
        "Fiji Standard Time",
    ] {
        let zone = TimeZone::find(name, &registry()).unwrap();
        let offsets = zone.offsets();
        let changes = offsets.list();
        let mut place = 0;
        for moment in (1_104_537_600_000..1_577_836_800_000).step_by(hour as usize) {
            while changes
                .get(place + 1)
                .is_some_and(|(from, _)| from * SECOND <= moment)
            {
                place += 1;
            }
            assert_eq!(changes[place].1, zone.offset_at(moment), "{name} {moment}");
        }
    }
}

#[test]
fn a_day_belongs_to_the_viewers_clock() {
    let zone = local(&windows(BERLIN));
    assert_eq!(zone.id, BERLIN);
    assert_eq!(zone.offset_at(WINTER), 60);
    assert_eq!(zone.offset_at(SUMMER), 120);
    let day = SUMMER / DAY;
    assert_eq!(zone.day_at(day * DAY - 2 * 60 * MINUTE), day);
    assert_eq!(zone.day_at(day * DAY - 2 * 60 * MINUTE - 1), day - 1);
    assert_eq!(zone.midnight(day), day * DAY - 2 * 60 * MINUTE);
}

#[test]
fn a_zone_without_adjusting_the_clock_keeps_its_offset() {
    let zone = local(&LocalZone {
        is_fixed: true,
        ..windows(BERLIN)
    });
    assert_eq!([zone.offset_at(WINTER), zone.offset_at(SUMMER)], [60, 60]);
}

/// Windows doesn't always say which one it is.
#[test]
fn a_zone_without_its_name_is_found_by_its_rule() {
    let nameless = |zone: LocalZone| LocalZone {
        key: String::new(),
        ..zone
    };
    let zone = nameless(windows(BERLIN));
    assert_eq!(local(&zone).id, BERLIN);
    // It isn't this one with another name: what Windows says is all there is.
    let other = LocalZone {
        standard_name: "Somewhere".to_owned(),
        ..zone.clone()
    };
    let zone_of_rule = local(&other);
    assert_eq!(zone_of_rule.id, "Somewhere");
    assert_eq!(zone_of_rule.offset_at(SUMMER), 120);
    let unnamed = LocalZone {
        standard_name: String::new(),
        ..zone
    };
    assert_eq!(local(&unnamed).id, "Local");
}

#[test]
fn without_a_zone_it_is_utc() {
    let zone = TimeZone::local(None, &registry());
    assert_eq!((zone.id.as_str(), zone.offset_at(SUMMER)), ("Local", 0));
    assert_eq!(zone.offsets().list().len(), 1);
}

#[test]
fn a_registry_that_makes_no_sense_has_no_zone() {
    let good = registry().zone(BERLIN).unwrap();
    let years = |years| ZoneEntry {
        years: Some(years),
        ..good.clone()
    };
    let one = |first, last, rules| YearRules { first, last, rules };
    let mut thirteenth = good.rule.unwrap();
    thirteenth.daylight.month = 13;
    let far = ZoneRule {
        bias: 15 * 60,
        ..good.rule.unwrap()
    };
    let broken = [
        ZoneEntry::default(),
        ZoneEntry {
            rule: Some(thirteenth),
            ..good.clone()
        },
        ZoneEntry {
            rule: Some(far),
            ..good.clone()
        },
        years(one(None, Some(2007), vec![])),
        years(one(Some(2008), Some(2007), vec![])),
        years(one(Some(2007), Some(2008), vec![good.rule, None])),
    ];
    for entry in broken {
        let zones = Zones(vec![("Broken".to_owned(), entry)]);
        assert_eq!(TimeZone::find("Broken", &zones), None);
    }
    assert!(ZoneRule::read(&[0; 43]).is_none());
}

/// The registry's zone is broken, but Windows itself says enough.
#[test]
fn a_rule_without_sense_leaves_the_offset() {
    let mut zone = LocalZone {
        key: String::new(),
        standard_name: "Somewhere".to_owned(),
        ..windows(BERLIN)
    };
    zone.rule.daylight.hour = 24;
    let zone = local(&zone);
    assert_eq!([zone.offset_at(WINTER), zone.offset_at(SUMMER)], [60, 60]);
}

/// .NET's answers, for a console whose clock shows UTC.
#[test]
fn a_servers_time_is_read_as_it_was() {
    let zone = TimeZone::local(None, &registry());
    let samples = [
        ("2026-11-02T03:00:00Z", Some(1_793_588_400_000)),
        ("2026-11-02T03:00:00.5Z", Some(1_793_588_400_500)),
        ("2026-11-02T03:00:00.123456789Z", Some(1_793_588_400_123)),
        (
            "2026-11-02T03:00:00.1234567890123456Z",
            Some(1_793_588_400_123),
        ),
        ("2026-11-02T03:00:00.12345678901234567Z", None),
        ("2026-11-02T12:00:00+09:00", Some(1_793_588_400_000)),
        ("2026-11-02T12:00:00+09", Some(1_793_588_400_000)),
        ("2026-11-02T12:00:00+0900", None),
        ("2026-11-02T12:00:00-14:00", Some(1_793_671_200_000)),
        ("2026-11-02T12:00:00+14:01", None),
        ("2026-11-02T12:00:00+13:60", None),
        ("2026-11-02", Some(1_793_577_600_000)),
        ("2026-11-02T", None),
        ("2026-11-02T03", None),
        ("2026-11-02T03:15", Some(1_793_589_300_000)),
        ("2026-11-02T03:15Z", Some(1_793_589_300_000)),
        ("2026-11-02T03:15+01:00", Some(1_793_585_700_000)),
        ("2026-11-02T03:15:30", Some(1_793_589_330_000)),
        ("2026-11-02T03:15:30.", None),
        ("2026-11-02T03:15:30.Z", Some(1_793_589_330_000)),
        ("2026-11-02T03:15:30.25", Some(1_793_589_330_250)),
        ("2026-11-02t03:15:30Z", None),
        ("2026-11-02T03:15:30z", None),
        ("2026-11-02 03:15:30Z", None),
        (" 2026-11-02T03:15:30Z\n", Some(1_793_589_330_000)),
        ("2026-11-02T24:00:00Z", Some(1_793_664_000_000)),
        ("2026-11-02T24:00:01Z", None),
        ("2026-11-02T24:00:00.00000001Z", Some(1_793_664_000_000)),
        ("2026-11-02T24:00:00.0000001Z", None),
        ("2026-11-02T23:59:60Z", None),
        ("2026-11-02T23:60:00Z", None),
        ("2026-02-29T00:00:00Z", None),
        ("2028-02-29T00:00:00Z", Some(1_835_395_200_000)),
        ("2026-13-01", None),
        ("0000-01-01", None),
        ("0001-01-01T00:00:00Z", Some(-62_135_596_800_000)),
        ("0001-01-01T00:00:00+01:00", None),
        ("9999-12-31T23:59:59Z", Some(253_402_300_799_000)),
        ("9999-12-31T23:59:59-01:00", None),
        ("9999-12-31T24:00:00Z", None),
        ("2026-1-02", None),
        ("26-01-02", None),
        ("soon", None),
        ("", None),
        ("2026-11-02T03:15:3", None),
        ("2026-11-02T03:15:30+", None),
        ("2026-11-02T03:15:30+1", None),
        ("2026-11-02T03:15:30+01:", None),
        ("2026-11-02T03:15:30Z ", Some(1_793_589_330_000)),
        ("2026-11-02T03:15:30ZZ", None),
        ("+026-11-02", None),
        ("2026-11-02T+3:15", None),
        ("1969-12-31T23:59:59.9999999Z", Some(-1)),
    ];
    for (text, moment) in samples {
        assert_eq!(zone.moment(text), moment, "{text:?}");
    }
}

#[test]
fn a_time_without_an_offset_is_the_viewers() {
    let zone = local(&windows(BERLIN));
    assert_eq!(zone.moment("2026-07-15T02:00:00"), Some(SUMMER));
    assert_eq!(zone.moment("2026-07-15"), Some(SUMMER - 2 * 60 * MINUTE));
}
