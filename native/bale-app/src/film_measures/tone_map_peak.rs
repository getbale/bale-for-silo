//! The brightest light that the tone map counts with, and where it has that from: the statistics' row "Tone-map peak", and one line
//! in the log for each film and each change.

use bale_core::dotnet::format_fixed;

/// bale_gpu's `BaleToneMapPeakInfo`: of the newest stage.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Info {
    pub stage: u64,
    /// 0: no picture in PQ or HLG yet.
    pub changes: u32,
    pub source: u32,
    pub peak_nits: f32,
    pub config_peak_nits: f32,
    pub max_cll: u32,
    pub mastering_max_nits: f32,
    pub transfer: u32,
    pub flags: u32,
}

/// Of one film.
#[derive(Debug)]
pub struct ToneMapPeak {
    /// The last stage before the film. None: bale_gpu was busy.
    baseline: Option<u64>,
    /// The stage and its changes that the log has.
    logged: (u64, u32),
    row: String,
}

impl ToneMapPeak {
    pub fn new(baseline: Option<u64>) -> Self {
        let row = if baseline.is_some() {
            "no tone-map stage"
        } else {
            "unavailable (native snapshot busy at mount)"
        };
        Self {
            baseline,
            logged: (0, 0),
            row: row.to_owned(),
        }
    }

    /// The row. None for `info`: bale_gpu is busy, so the last one stays.
    pub fn read(&mut self, info: Option<&Info>, log: &mut dyn FnMut(&str)) -> String {
        let is_ours = |info: &&Info| self.baseline.is_some_and(|last| info.stage > last);
        if let Some(info) = info.filter(is_ours) {
            if info.changes == 0 {
                self.row = format!("no PQ or HLG frame yet · stage {}", info.stage);
            } else {
                self.row = describe(info);
                let change = (info.stage, info.changes);
                if change != self.logged {
                    log(&format!("Bale tone map peak: {}", self.row));
                    self.logged = change;
                }
            }
        }
        self.row.clone()
    }
}

fn describe(info: &Info) -> String {
    let source = match info.source {
        1 => "config",
        2 => "maxcll",
        3 => "mastering",
        _ => "unknown",
    };
    let transfer = match info.transfer {
        16 => "PQ".to_owned(),
        18 => "HLG".to_owned(),
        other => format!("transfer {other}"),
    };
    let max_cll = match info.max_cll {
        0 => "none".to_owned(),
        nits => nits.to_string(),
    };
    let or = |value: f32, none: &str| {
        if value > 0.0 {
            nits(value)
        } else {
            none.to_owned()
        }
    };
    let fixed = if info.flags & 1 != 0 {
        " · debug fixedpeak"
    } else {
        ""
    };
    // Without a word it is the two pixel passes (docs/gpu-tone-map.md, "The compute pass").
    let pass = match info.flags {
        flags if flags & 2 != 0 => " · compute pass FAILED",
        flags if flags & 4 != 0 => " · compute pass",
        _ => "",
    };
    format!(
        "{} nits from {source} ({transfer} · MaxCLL {max_cll} · mastering {} · config {}){fixed}{pass} · stage {}",
        nits(info.peak_nits),
        or(info.mastering_max_nits, "none"),
        or(info.config_peak_nits, "unset"),
        info.stage
    )
}

/// With three decimals at most.
fn nits(value: f32) -> String {
    let text = format_fixed(f64::from(value), 3);
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn max_cll() -> Info {
        Info {
            stage: 3,
            changes: 1,
            source: 2,
            peak_nits: 1500.0,
            config_peak_nits: 1000.0,
            max_cll: 1500,
            mastering_max_nits: 4000.0,
            transfer: 16,
            flags: 0,
        }
    }

    fn read(peak: &mut ToneMapPeak, info: &Info) -> (String, Option<String>) {
        let mut lines = Vec::new();
        let row = peak.read(Some(info), &mut |line| lines.push(line.to_owned()));
        assert!(lines.len() <= 1);
        (row, lines.pop())
    }

    #[test]
    fn each_film_has_one_line_and_another_for_each_change() {
        let mut peak = ToneMapPeak::new(Some(2));
        let words =
            "1500 nits from maxcll (PQ · MaxCLL 1500 · mastering 4000 · config 1000) · stage 3";
        let line = Some(format!("Bale tone map peak: {words}"));
        assert_eq!(read(&mut peak, &max_cll()), (words.to_owned(), line));
        assert_eq!(read(&mut peak, &max_cll()).1, None);
        let mastering = Info {
            changes: 2,
            source: 3,
            peak_nits: 1000.0,
            max_cll: 4000,
            mastering_max_nits: 1000.0,
            ..max_cll()
        };
        let (row, line) = read(&mut peak, &mastering);
        assert!(row.starts_with("1000 nits from mastering (PQ · MaxCLL 4000 · mastering 1000"));
        assert!(line.is_some());
        // A stage that comes after it counts its changes anew.
        let next = Info {
            stage: 4,
            ..max_cll()
        };
        assert!(read(&mut peak, &next).1.is_some());
        assert_eq!(size_of::<Info>(), 40);
    }

    #[test]
    fn an_older_stage_and_one_without_a_picture_say_nothing() {
        let mut peak = ToneMapPeak::new(Some(3));
        let none = "no tone-map stage".to_owned();
        assert_eq!(read(&mut peak, &max_cll()), (none, None));
        let fresh = Info {
            stage: 4,
            changes: 0,
            ..max_cll()
        };
        let waits = "no PQ or HLG frame yet · stage 4".to_owned();
        assert_eq!(read(&mut peak, &fresh), (waits.clone(), None));
        assert_eq!(peak.read(None, &mut |_| panic!("nothing is new")), waits);
        let busy = "unavailable (native snapshot busy at mount)".to_owned();
        assert_eq!(read(&mut ToneMapPeak::new(None), &max_cll()), (busy, None));
    }

    #[test]
    fn the_switch_and_the_pass_are_named() {
        let mut hlg = Info {
            stage: 1,
            changes: 1,
            source: 1,
            peak_nits: 1000.5,
            transfer: 18,
            flags: 1,
            ..Info::default()
        };
        let begins = "1000.5 nits from config (HLG · MaxCLL none · mastering none · config unset)";
        for (flags, ends) in [
            (1, " · debug fixedpeak · stage 1"),
            (4, " · compute pass · stage 1"),
            (2, " · compute pass FAILED · stage 1"),
        ] {
            hlg.flags = flags;
            assert_eq!(describe(&hlg), format!("{begins}{ends}"));
        }
        (hlg.source, hlg.transfer) = (9, 1);
        assert!(describe(&hlg).contains("from unknown (transfer 1 ·"));
    }
}
