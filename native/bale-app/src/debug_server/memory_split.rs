//! The line of `mem` that says who has the app's memory. What nobody counts, as the system's decoders, is in the rest.

const MIB: u128 = 1024 * 1024;

/// In bytes. None: not counted.
#[derive(Clone, Copy, Debug, Default)]
pub struct Parts {
    pub total: Option<u64>,
    pub video: Option<u64>,
    pub ffmpeg: Option<u64>,
    /// Of Bale's own library, of bale_gpu and of rav1g.
    pub core: Option<u64>,
    pub gpu: Option<u64>,
    pub rav1g: Option<u64>,
    pub managed: u64,
    pub artwork: Option<u64>,
}

/// Tenths of a MiB, of which a half counts as a whole.
fn tenths(bytes: u128) -> i128 {
    ((bytes * 10 + MIB / 2) / MIB) as i128
}

fn number(tenths: i128) -> String {
    match tenths % 10 {
        0 => format!("{}", tenths / 10),
        rest => format!("{}.{rest}", tenths / 10),
    }
}

/// A little is not nothing.
fn heap(bytes: Option<u128>) -> String {
    match bytes {
        None => "n/a".to_owned(),
        Some(bytes) => match tenths(bytes) {
            0 if bytes > 0 => "<0.1".to_owned(),
            tenths => number(tenths),
        },
    }
}

fn or_not(tenths: Option<i128>) -> String {
    tenths.map_or_else(|| "n/a".to_owned(), number)
}

/// Each part is rounded once and the rest is what the shown numbers leave, so that the line adds up.
pub fn describe(parts: &Parts) -> String {
    let wide = |bytes: Option<u64>| bytes.map(u128::from);
    let shown = |bytes: Option<u64>| wide(bytes).map(tenths);
    let rust = [parts.core, parts.gpu, parts.rav1g];
    let is_partial = rust.iter().any(Option::is_none);
    let rust = rust.iter().flatten().map(|bytes| u128::from(*bytes));
    let rust = rust.reduce(|sum, bytes| sum + bytes);
    let managed = u128::from(parts.managed);

    let counted = [
        shown(parts.video),
        shown(parts.ffmpeg),
        rust.map(tenths),
        Some(tenths(managed)),
        shown(parts.artwork),
    ];
    let counted: i128 = counted.into_iter().flatten().sum();
    let left = shown(parts.total).map(|total| total - counted);

    // The parts are read one after another and some are estimates: together they may be more than the whole.
    let all = [
        wide(parts.video),
        wide(parts.ffmpeg),
        rust,
        Some(managed),
        wide(parts.artwork),
    ];
    let all: u128 = all.into_iter().flatten().sum();
    let excess = wide(parts.total).map_or(0, |total| all.saturating_sub(total));
    let shown_excess = tenths(excess).max(-left.unwrap_or(0));
    let excess = match shown_excess {
        0 if excess == 0 => String::new(),
        shown => {
            let shown = if shown == 0 {
                "<0.1".to_owned()
            } else {
                number(shown)
            };
            format!("; counted parts exceed total by {shown} MiB (estimates/sample timing)")
        }
    };
    format!(
        "Memory split: total {} MiB = video {} (Bale/fork GPU, swap-chain estimate) + FFmpeg {} + Rust {}{} (core {}, gpu {}, \
         rav1g {}) + .NET {} + artwork {} + other {} (UI framework, system decode/MF, driver, uncounted){excess}",
        or_not(shown(parts.total)),
        or_not(shown(parts.video)),
        heap(wide(parts.ffmpeg)),
        heap(rust),
        if rust.is_some() && is_partial {
            " counted"
        } else {
            ""
        },
        heap(wide(parts.core)),
        heap(wide(parts.gpu)),
        heap(wide(parts.rav1g)),
        number(tenths(managed)),
        shown(parts.artwork).map_or_else(|| "n/a".to_owned(), |art| format!("~{}", number(art))),
        or_not(left.map(|left| left.max(0))),
    )
}

/// The same heaps to the byte.
pub fn describe_heaps(core: Option<u64>, gpu: Option<u64>, rav1g: Option<u64>) -> String {
    let bytes = |bytes: Option<u64>| bytes.map_or_else(|| "n/a".to_owned(), |b| b.to_string());
    format!(
        "Rust heap requested bytes: core {}, gpu {}, rav1g {} (live Rust allocations; COM/D3D/MF and allocator overhead excluded)",
        bytes(core),
        bytes(gpu),
        bytes(rav1g)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIB: u64 = 1024 * 1024;
    const VIDEO: &str = " (Bale/fork GPU, swap-chain estimate)";
    const OTHER: &str = " (UI framework, system decode/MF, driver, uncounted)";

    fn parts() -> Parts {
        Parts {
            total: Some(508 * MIB),
            video: Some(210 * MIB),
            ffmpeg: None,
            core: Some(3 * MIB),
            gpu: Some(9 * MIB),
            rav1g: Some(12 * MIB),
            managed: 25 * MIB,
            artwork: Some(40 * MIB),
        }
    }

    fn nothing(total: Option<u64>) -> Parts {
        Parts {
            total,
            video: Some(0),
            ffmpeg: None,
            core: Some(0),
            gpu: Some(0),
            rav1g: Some(0),
            managed: 0,
            artwork: Some(0),
        }
    }

    fn has(parts: &Parts, text: &str) {
        let line = describe(parts);
        assert!(line.contains(text), "{line}");
    }

    #[test]
    fn the_parts_and_the_rest_add_up() {
        assert_eq!(
            describe(&parts()),
            format!(
                "Memory split: total 508 MiB = video 210{VIDEO} + FFmpeg n/a + Rust 24 (core 3, gpu 9, rav1g 12) + .NET 25 + \
                 artwork ~40 + other 209{OTHER}"
            )
        );
        let ffmpeg = Some(38 * MIB);
        assert_eq!(
            describe(&Parts { ffmpeg, ..parts() }),
            format!(
                "Memory split: total 508 MiB = video 210{VIDEO} + FFmpeg 38 + Rust 24 (core 3, gpu 9, rav1g 12) + .NET 25 + \
                 artwork ~40 + other 171{OTHER}"
            )
        );
        let ffmpeg = Some(1000);
        let total = Some(10 * MIB);
        has(
            &Parts {
                ffmpeg,
                ..nothing(total)
            },
            "FFmpeg <0.1",
        );
    }

    #[test]
    fn what_is_not_counted_is_in_the_rest_and_never_zero() {
        let rav1g = None;
        assert_eq!(
            describe(&Parts { rav1g, ..parts() }),
            format!(
                "Memory split: total 508 MiB = video 210{VIDEO} + FFmpeg n/a + Rust 12 counted (core 3, gpu 9, rav1g n/a) + \
                 .NET 25 + artwork ~40 + other 221{OTHER}"
            )
        );
        let bare = Parts {
            total: Some(100 * MIB),
            managed: 25 * MIB,
            ..Parts::default()
        };
        assert_eq!(
            describe(&bare),
            format!(
                "Memory split: total 100 MiB = video n/a{VIDEO} + FFmpeg n/a + Rust n/a (core n/a, gpu n/a, rav1g n/a) + \
                 .NET 25 + artwork n/a + other 75{OTHER}"
            )
        );
        has(&nothing(None), "other n/a");
        has(&nothing(Some(0)), "Rust 0 (core 0, gpu 0, rav1g 0)");
    }

    #[test]
    fn the_sum_is_that_of_the_rounded_numbers() {
        let parts = Parts {
            total: Some(10 * MIB + 60_000),
            video: Some(2 * MIB + 40_000),
            ffmpeg: None,
            core: Some(64_000),
            gpu: Some(64_000),
            rav1g: Some(64_000),
            managed: MIB + 64_000,
            artwork: Some(MIB + 64_000),
        };
        assert_eq!(
            describe(&parts),
            format!(
                "Memory split: total 10.1 MiB = video 2{VIDEO} + FFmpeg n/a + Rust 0.2 (core 0.1, gpu 0.1, rav1g 0.1) + \
                 .NET 1.1 + artwork ~1.1 + other 5.7{OTHER}"
            )
        );
    }

    #[test]
    fn more_than_the_whole_leaves_no_rest_and_says_so() {
        let video = Some(2 * MIB);
        let over = Parts {
            video,
            ..nothing(Some(MIB))
        };
        has(&over, "other 0 ");
        has(&over, "counted parts exceed total by 1 MiB");

        let all = Some(u64::MAX);
        let huge = Parts {
            total: all,
            video: all,
            ffmpeg: None,
            core: all,
            gpu: all,
            rav1g: all,
            managed: u64::MAX,
            artwork: all,
        };
        has(&huge, "other 0 ");
        has(&huge, "counted parts exceed total");

        let video = Some(MIB);
        let exact = Parts {
            video,
            ..nothing(Some(MIB))
        };
        assert!(!describe(&exact).contains("exceed"));
        let unknown = Parts {
            video,
            ..nothing(None)
        };
        assert!(!describe(&unknown).contains("exceed"));
        let video = Some(MIB + 1);
        let little = Parts {
            video,
            ..nothing(Some(MIB))
        };
        has(&little, "counted parts exceed total by <0.1 MiB");

        // The first reading on a console, whose pictures were an estimate.
        let first = Parts {
            rav1g: None,
            managed: (27.6 * MIB as f64) as u64,
            artwork: Some((258.9 * MIB as f64) as u64),
            ..nothing(Some((284.6 * MIB as f64) as u64))
        };
        has(&first, "other 0 ");
        has(&first, "counted parts exceed total by 1.9 MiB");
    }

    #[test]
    fn a_small_heap_is_not_shown_as_nothing() {
        let small = Parts {
            core: Some(1),
            gpu: Some(4096),
            rav1g: None,
            managed: 25 * MIB,
            ..nothing(Some(100 * MIB))
        };
        has(&small, "Rust <0.1 counted (core <0.1, gpu <0.1, rav1g n/a)");
        has(&small, "other 75 ");
        assert_eq!(
            describe_heaps(Some(1), Some(4096), None),
            "Rust heap requested bytes: core 1, gpu 4096, rav1g n/a (live Rust allocations; COM/D3D/MF and allocator overhead \
             excluded)"
        );
        assert!(describe_heaps(Some(0), Some(0), None).contains("core 0, gpu 0, rav1g n/a"));
        // Each is less than a tenth, and together they are one.
        let each = Some(40_000);
        let three = Parts {
            core: each,
            gpu: each,
            rav1g: each,
            ..nothing(Some(MIB))
        };
        has(&three, "Rust 0.1 (core <0.1, gpu <0.1, rav1g <0.1)");
    }
}
