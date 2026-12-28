//! What Bale's own libraries keep on the GPU, as bale_gpu counts it.

use std::fmt::Write as _;

use super::{mib, signed_mib};

pub const UNAVAILABLE: &str = "GPU ledger: unavailable\n";

/// One kind of thing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    pub category: u32,
    pub count: i32,
    pub bytes: i64,
    pub peak: i64,
    /// How often more went than was there.
    pub underflows: u64,
}

fn name(category: u32) -> &'static str {
    match category {
        1 => "bale_gpu tone map",
        2 => "bale_gpu film grain",
        3 => "bale_gpu subtitle overlay",
        4 => "bale_gpu engine target/staging",
        5 => "bale_gpu zero-copy resources (retired, unused)",
        16 => "d3d11va decoder texture array",
        17 => "stage output (tone map/downscale output)",
        18 => "dav1d upload pool + staging ring",
        19 => "rav1g output images",
        20 => "rav1g process device present",
        21 => "d3d11va copy pool / rav1g direct-copy textures",
        22 => "rav1g decoder buffers",
        32 => "Bale player swap chain (estimate)",
        _ => "reserved/unassigned",
    }
}

pub fn counted(entries: &[Entry]) -> u64 {
    let bytes = |entry: &Entry| u64::try_from(entry.bytes).unwrap_or(0);
    entries.iter().map(bytes).sum()
}

/// `usage`: the app's memory, in which textures count too.
pub fn describe(entries: Option<&[Entry]>, usage: Option<u64>) -> String {
    let Some(entries) = entries else {
        return UNAVAILABLE.to_owned();
    };
    let mut text = "GPU ledger (Bale/fork-owned resources + player swap-chain estimate; system decoder/MF allocations remain \
                    uncounted):\n"
        .to_owned();
    for entry in entries {
        _ = write!(
            text,
            "  {} {}: count {} · current {} · peak {}",
            entry.category,
            name(entry.category),
            entry.count,
            signed_mib(entry.bytes as f64),
            signed_mib(entry.peak as f64)
        );
        if entry.underflows > 0 {
            _ = write!(text, " · underflows {}", entry.underflows);
        }
        text.push('\n');
    }
    let total = counted(entries);
    let rest = usage.map_or_else(
        || "unavailable".to_owned(),
        |usage| {
            let rest = mib(usage.saturating_sub(total));
            if usage < total {
                format!("{rest} (counted parts exceed total; estimates/sample timing)")
            } else {
                rest
            }
        },
    );
    _ = writeln!(
        text,
        "  counted total: {}\n  rest of app memory = app memory minus counted total: {rest} (CPU heaps, Media Foundation, driver, \
         rav1g internals, padding, uninstrumented textures)",
        mib(total)
    );
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIB: i64 = 1024 * 1024;

    fn entry(category: u32, count: i32, bytes: i64, peak: i64) -> Entry {
        Entry {
            category,
            count,
            bytes,
            peak,
            underflows: 0,
        }
    }

    #[test]
    fn a_ledger_has_a_line_for_each_kind_and_the_rest() {
        let mut lost = entry(99, -1, -MIB, 0);
        lost.underflows = 2;
        let entries = [
            entry(1, 2, 3 * MIB / 2, 8 * MIB),
            entry(32, 0, 0, 158 * MIB / 10),
            lost,
        ];
        assert_eq!(
            describe(Some(&entries), Some(148 * MIB as u64)),
            "GPU ledger (Bale/fork-owned resources + player swap-chain estimate; system decoder/MF allocations remain uncounted):\n  \
             1 bale_gpu tone map: count 2 · current 1.5 MiB · peak 8.0 MiB\n  \
             32 Bale player swap chain (estimate): count 0 · current 0.0 MiB · peak 15.8 MiB\n  \
             99 reserved/unassigned: count -1 · current -1.0 MiB · peak 0.0 MiB · underflows 2\n  \
             counted total: 1.5 MiB\n  \
             rest of app memory = app memory minus counted total: 146.5 MiB (CPU heaps, Media Foundation, driver, rav1g \
             internals, padding, uninstrumented textures)\n"
        );
    }

    #[test]
    fn what_cannot_be_read_is_said() {
        assert_eq!(describe(None, Some(1)), "GPU ledger: unavailable\n");
        let entries = [entry(17, 1, 2 * MIB, 2 * MIB)];
        let text = describe(Some(&entries), None);
        assert!(
            text.contains("counted total: unavailable (CPU heaps"),
            "{text}"
        );
        let text = describe(Some(&entries), Some(MIB as u64));
        let over = "counted total: 0.0 MiB (counted parts exceed total; estimates/sample timing) (CPU heaps";
        assert!(text.contains(over), "{text}");
    }
}
