//! How much may be added now, in which pieces, and when all of it has to go. What the CPU and the GPU take counts in one pool on
//! the Xbox (AGENTS.md, "Console resource limits"), so there is one ceiling.

use crate::debug_server::memory::{AppMemory, mib};
use crate::debug_server::request::{Query, whole};

pub const MIB: u64 = 1024 * 1024;
const MOST_MIB: u64 = 4096;
/// A block of native memory, and the largest texture of bale_gpu's probe.
const CHUNK: u64 = 64 * MIB;
/// Stays free below the limit.
const HEADROOM: u64 = 200 * MIB;
/// Once the app is this near its limit, everything goes.
pub const SHED: u64 = 100 * MIB;
/// The probe's first step makes two textures that it measures copies with.
const FIRST_PAIR: u64 = 2 * CHUNK;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Cpu,
    Gpu,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    pub kind: Kind,
    pub mib: u64,
}

impl Size {
    pub fn bytes(self) -> u64 {
        self.mib * MIB
    }
}

/// Exactly one of `cpu=<MiB>`, `gpu=<MiB>` and `action=release`. None: something else. Some(None): the release.
pub fn read(query: &Query) -> Option<Option<Size>> {
    let (key, value) = query.pairs().next().filter(|_| query.len() == 1)?;
    let kind = match key {
        "action" => return (value == "release").then_some(None),
        "cpu" => Kind::Cpu,
        "gpu" => Kind::Gpu,
        _ => return None,
    };
    let is_plain = (1..=4).contains(&value.len()) && !value.starts_with('0');
    let mib = whole(value).filter(|mib| is_plain && *mib <= MOST_MIB)?;
    Some(Some(Size { kind, mib }))
}

fn ceiling(limit: u64) -> u64 {
    limit.saturating_sub(HEADROOM)
}

fn room(memory: &AppMemory) -> u64 {
    ceiling(memory.limit).saturating_sub(memory.usage)
}

pub fn fits(memory: &AppMemory, bytes: u64) -> bool {
    bytes <= room(memory)
}

/// The app is above it already, as when a lower limit is coming.
pub fn is_above_ceiling(usage: u64, limit: u64) -> bool {
    usage > ceiling(limit)
}

pub fn must_shed(memory: &AppMemory) -> bool {
    memory.usage >= memory.limit || memory.limit - memory.usage < SHED
}

/// Why there is nothing of it. None: it fits now.
pub fn refusal(size: Size, memory: &AppMemory, is_fresh: bool) -> Option<String> {
    let bytes = size.bytes();
    if size.kind == Kind::Gpu && is_fresh && bytes < FIRST_PAIR {
        let least = FIRST_PAIR / MIB;
        return Some(format!(
            "refused: the first gpu request must be at least {least} MiB (its device starts with two 64 MiB copy-timing textures)\n"
        ));
    }
    if fits(memory, bytes) {
        return None;
    }
    Some(format!(
        "refused: +{} MiB would take App memory from {} to {}, above the ceiling {} (AppMemoryUsageLimit {} - 200 MiB); at most {} \
         MiB fits now\n",
        size.mib,
        mib(memory.usage),
        mib(memory.usage.saturating_add(bytes)),
        mib(ceiling(memory.limit)),
        mib(memory.limit),
        room(memory) / MIB
    ))
}

/// Whole blocks, then what is left.
pub fn chunks(bytes: u64) -> impl Iterator<Item = u64> {
    let last = Some(bytes % CHUNK).filter(|left| *left > 0);
    (0..bytes / CHUNK).map(|_| CHUNK).chain(last)
}

/// What the probe is asked for, and what that adds. A fresh one's first step asks for nothing and makes its pair, which counts.
/// Then one texture at a time, so that the ceiling is looked at before each.
pub fn gpu_steps(bytes: u64, is_fresh: bool) -> Vec<(u64, u64)> {
    let pair = is_fresh.then_some((0, FIRST_PAIR));
    let Some(left) = bytes.checked_sub(pair.map_or(0, |(_, adds)| adds)) else {
        return Vec::new();
    };
    pair.into_iter()
        .chain(chunks(left).map(|chunk| (chunk, chunk)))
        .collect()
}

/// Without what is held, the app's memory is its own.
pub fn describe(cpu: u64, blocks: u64, gpu: u64, memory: &AppMemory) -> String {
    let held = cpu + gpu;
    format!(
        "held {} (cpu {} in {blocks} blocks · gpu {}) · App memory without it {} · ceiling {} (limit - 200 MiB) · room {}",
        mib(held),
        mib(cpu),
        mib(gpu),
        mib(memory.usage.saturating_sub(held)),
        mib(ceiling(memory.limit)),
        mib(room(memory))
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An Xbox Series X gives this to an app that plays HEVC.
    const LIMIT: u64 = 3328 * MIB;

    fn at(usage: u64) -> AppMemory {
        AppMemory::of(usage, LIMIT)
    }

    fn query(key: &str, value: &str) -> Query {
        Query::of(&[(key, value)])
    }

    #[test]
    fn a_request_is_one_size_or_the_release() {
        let sizes = [
            ("cpu", "1", Kind::Cpu, 1),
            ("cpu", "512", Kind::Cpu, 512),
            ("gpu", "128", Kind::Gpu, 128),
            ("gpu", "4096", Kind::Gpu, 4096),
        ];
        for (key, value, kind, mib) in sizes {
            let size = read(&query(key, value)).unwrap().unwrap();
            assert_eq!(size, Size { kind, mib });
            assert_eq!(size.bytes(), mib * MIB);
        }
        assert_eq!(read(&query("action", "release")), Some(None));
    }

    #[test]
    fn anything_else_is_none() {
        assert_eq!(read(&Query::default()), None);
        let sizes = [
            "", "0", "00", "0512", "4097", "9999", "10000", "-1", "+1", " 1", "1 ", "1.0", "1e2",
            "0x10", "512MiB", "release", "1.5",
        ];
        for value in sizes {
            assert_eq!(read(&query("cpu", value)), None, "{value}");
            assert_eq!(read(&query("gpu", value)), None, "{value}");
        }
        for value in ["", "Release", "free", "1"] {
            assert_eq!(read(&query("action", value)), None, "{value}");
        }
        for second in [("gpu", "512"), ("action", "release")] {
            assert_eq!(read(&Query::of(&[("cpu", "512"), second])), None);
        }
        assert_eq!(read(&query("mib", "512")), None);
        assert_eq!(read(&query("CPU", "512")), None);
    }

    #[test]
    fn the_ceiling_is_200_mib_below_the_limit() {
        assert_eq!(ceiling(LIMIT), 3128 * MIB);
        assert_eq!(room(&at(468 * MIB)), 2660 * MIB);
        assert!(fits(&at(468 * MIB), 2660 * MIB));
        assert!(!fits(&at(468 * MIB), 2660 * MIB + 1));
        // Nothing fits at it or above.
        for usage in [3128 * MIB, 3300 * MIB, u64::MAX] {
            assert_eq!(room(&at(usage)), 0);
        }
        assert!(!fits(&at(3128 * MIB), 1));
        assert!(fits(&at(3128 * MIB), 0));
        // Such a limit leaves no room at all.
        assert_eq!(ceiling(200 * MIB), 0);
        assert_eq!(ceiling(0), 0);
        assert!(!fits(&AppMemory::of(0, 200 * MIB), 1));
        assert!(fits(&AppMemory::of(0, u64::MAX), 4096 * MIB));
    }

    #[test]
    fn a_refusal_says_why_and_what_fits() {
        let refusal =
            |kind, mib, usage, is_fresh| refusal(Size { kind, mib }, &at(usage), is_fresh);
        let usage = 468 * MIB;
        assert_eq!(refusal(Kind::Cpu, 2660, usage, true), None);
        assert_eq!(
            refusal(Kind::Cpu, 2661, usage, true).unwrap(),
            "refused: +2661 MiB would take App memory from 468.0 MiB to 3129.0 MiB, above the ceiling 3128.0 MiB \
             (AppMemoryUsageLimit 3328.0 MiB - 200 MiB); at most 2660 MiB fits now\n"
        );
        // A part of a MiB doesn't count.
        for usage in [3127 * MIB + MIB / 2, 3300 * MIB] {
            let refusal = refusal(Kind::Cpu, 1, usage, false).unwrap();
            assert!(refusal.ends_with("at most 0 MiB fits now\n"), "{refusal}");
        }
        let half = refusal(Kind::Cpu, 1, 3127 * MIB + MIB / 2, false).unwrap();
        assert!(half.contains("from 3127.5 MiB to 3128.5 MiB"), "{half}");

        assert_eq!(refusal(Kind::Gpu, 2660, usage, false), None);
        assert!(refusal(Kind::Gpu, 2661, usage, false).is_some());
        assert_eq!(refusal(Kind::Gpu, 64, usage, false), None);
        assert_eq!(
            refusal(Kind::Gpu, 127, usage, true).unwrap(),
            "refused: the first gpu request must be at least 128 MiB (its device starts with two 64 MiB copy-timing textures)\n"
        );
        assert_eq!(refusal(Kind::Gpu, 128, usage, true), None);
        assert!(refusal(Kind::Gpu, 128, 3100 * MIB, true).is_some());
    }

    #[test]
    fn what_is_held_goes_near_the_limit() {
        for (usage, goes) in [
            (3128 * MIB, false),
            (3228 * MIB, false),
            (3228 * MIB + 1, true),
            (LIMIT, true),
            (u64::MAX, true),
        ] {
            assert_eq!(must_shed(&at(usage)), goes, "{usage}");
        }
        assert!(!is_above_ceiling(3128 * MIB, LIMIT));
        assert!(is_above_ceiling(3128 * MIB + 1, LIMIT));
        // The limit of an app in the background.
        assert!(is_above_ceiling(470 * MIB, 256 * MIB));
        assert!(!is_above_ceiling(470 * MIB, LIMIT));
    }

    #[test]
    fn it_is_taken_in_pieces_of_64_mib() {
        let pieces = |mib| {
            chunks(mib * MIB)
                .map(|bytes| bytes / MIB)
                .collect::<Vec<_>>()
        };
        assert_eq!(pieces(512), [64; 8]);
        assert_eq!(pieces(100), [64, 36]);
        assert_eq!(pieces(1), [1]);
        assert!(pieces(0).is_empty());
        assert_eq!(pieces(4096), [64; 64]);
    }

    #[test]
    fn a_fresh_probe_begins_with_its_pair() {
        let steps = |mib, is_fresh| {
            let steps = gpu_steps(mib * MIB, is_fresh).into_iter();
            steps
                .map(|(asked, adds)| (asked / MIB, adds / MIB))
                .collect::<Vec<_>>()
        };
        let mut half = vec![(0, 128)];
        half.extend([(64, 64); 6]);
        assert_eq!(steps(512, true), half);
        assert_eq!(steps(128, true), [(0, 128)]);
        assert_eq!(steps(200, true), [(0, 128), (64, 64), (8, 8)]);
        assert_eq!(steps(100, false), [(64, 64), (36, 36)]);
        assert!(steps(127, true).is_empty());
        for mib in [128, 129, 191, 192, 512, 4096] {
            let adds: u64 = steps(mib, true).iter().map(|(_, adds)| adds).sum();
            assert_eq!(adds, mib);
        }
        // The probe takes whole MiB, and one texture for each call.
        for (asked, _) in gpu_steps(4096 * MIB, true) {
            assert!(asked.is_multiple_of(MIB) && asked <= 64 * MIB);
        }
    }

    #[test]
    fn the_line_leaves_out_what_is_held() {
        assert_eq!(
            describe(0, 0, 0, &at(468 * MIB + MIB / 2)),
            "held 0.0 MiB (cpu 0.0 MiB in 0 blocks · gpu 0.0 MiB) · App memory without it 468.5 MiB · ceiling 3128.0 MiB \
             (limit - 200 MiB) · room 2659.5 MiB"
        );
        assert_eq!(
            describe(2560 * MIB, 40, 128 * MIB, &at(3088 * MIB)),
            "held 2688.0 MiB (cpu 2560.0 MiB in 40 blocks · gpu 128.0 MiB) · App memory without it 400.0 MiB · ceiling \
             3128.0 MiB (limit - 200 MiB) · room 40.0 MiB"
        );
        // The app's own reading may come later than what was taken.
        let early = describe(512 * MIB, 8, 0, &at(100 * MIB));
        assert!(early.contains("App memory without it 0.0 MiB"), "{early}");
    }
}
