//! `mem` and its neighbours as they are asked for.

use super::*;
use crate::debug_server::answer::CONFLICT;
use crate::debug_server::memory::{AppMemory, Counts, Entry, Managed, XboxMemory, describe_xbox};

const MIB: u64 = 1024 * 1024;

fn with(media: FakeMedia) -> Fake {
    Fake {
        media,
        ..Fake::default()
    }
}

fn app() -> FakeMedia {
    FakeMedia {
        managed: Some(Managed {
            heap: 21 * MIB / 10,
            heap_size: 12 * MIB / 10,
            committed: 56 * MIB / 10,
            fragmented: 2 * MIB / 10,
            collections: [4, 3, 2],
            idle_releases: 1,
        }),
        xbox: XboxMemory {
            general: (468 * MIB, 3328 * MIB),
            graphics: (0, 0),
        },
        counts: Counts {
            devices: (3, 2),
            handles: Some(1023),
            idle_releases: 0,
            trimmed: Some((3, 0)),
            is_rav1g_warm: true,
            core: Some(6_934_396),
            gpu: Some(248),
            ffmpeg: Some(100),
        },
        ledger: Some(vec![Entry {
            category: 32,
            count: 2,
            bytes: 16 * MIB as i64,
            peak: 16 * MIB as i64,
            underflows: 0,
        }]),
        ..FakeMedia::default()
    }
}

/// The lines as they were read from the console in C#, with other numbers.
const LINES: &str = "\
Managed heap: 2.1 MiB · GC heap size 1.2 MiB · GC committed 5.6 MiB · fragmented 0.2 MiB
Collections: gen0=4 gen1=3 gen2=2
App memory: 468.0 MiB of 3328.0 MiB · non-GC 462.4 MiB · level Low
Memory pressure: held 0.0 MiB (cpu 0.0 MiB in 0 blocks · gpu 0.0 MiB) · App memory without it 468.0 MiB · ceiling 3128.0 MiB (limit - 200 MiB) · room 2660.0 MiB
Memory events: increased=0 decreased=0 limit-changing=0
D3D11 devices: watched 3 destroyed 2 alive 1
Handles: 1023
Xbox memory: general 468.0 of 3328.0 MiB · graphics 0.0 of 0.0 MiB · total 468.0 of 3328.0 MiB
Playback resources: idle releases=1 trimmed=3 owned D3D11=0
UI residency: gone: Rust draws every page, and no menu is XAML's any more
UI lifetime: gone: Rust draws every page, and no menu is XAML's any more; rav1g-prewarm=requested
UI activity: gone: Rust draws every page, and no menu is XAML's any more
Reentry: nothing to switch any more: Rust draws every page, and keeps none drawn that nobody sees
Memory split: total 468 MiB = video 16 (Bale/fork GPU, swap-chain estimate) + FFmpeg <0.1 + Rust 6.6 counted (core 6.6, gpu <0.1, rav1g n/a) + .NET 5.6 + artwork n/a + other 439.8 (UI framework, system decode/MF, driver, uncounted)
Rust heap requested bytes: core 6934396, gpu 248, rav1g n/a (live Rust allocations; COM/D3D/MF and allocator overhead excluded)
GPU ledger (Bale/fork-owned resources + player swap-chain estimate; system decoder/MF allocations remain uncounted):
  32 Bale player swap chain (estimate): count 2 · current 16.0 MiB · peak 16.0 MiB
  counted total: 16.0 MiB
  rest of app memory = app memory minus counted total: 452.0 MiB (CPU heaps, Media Foundation, driver, rav1g internals, padding, uninstrumented textures)
";

#[test]
fn mem_says_who_has_the_memory() {
    let around = with(app());
    assert_eq!(ask(&around, "GET /mem"), said(OK, LINES));
    let forced = format!("Forced full GC + finalizers\n{LINES}");
    assert_eq!(ask(&around, "GET /mem?gc=1"), said(OK, &forced));
    let asked = ["read .NET collects=false", "read .NET collects=true"];
    assert_eq!(*around.media.done.borrow(), asked);
}

#[test]
fn a_program_without_net_has_the_same_lines() {
    let around = with(FakeMedia {
        managed: None,
        ..app()
    });
    let (status, text) = ask(&around, "GET /mem?gc=1");
    assert_eq!(status, OK);
    let nothing = "Managed heap: 0.0 MiB · GC heap size 0.0 MiB · GC committed 0.0 MiB · fragmented 0.0 MiB\nCollections: gen0=0 \
                   gen1=0 gen2=0\nApp memory: 468.0 MiB of 3328.0 MiB · non-GC 468.0 MiB · level Low\n";
    assert!(text.starts_with(nothing), "{text}");
    assert_eq!(text.lines().count(), LINES.lines().count());
}

#[test]
fn what_cannot_be_read_is_said() {
    let around = with(FakeMedia::default());
    around.media.machine.fails.set(true);
    let (status, text) = ask(&around, "GET /mem");
    assert_eq!(status, OK);
    for line in [
        "App memory: unavailable (0x80004005)",
        "D3D11 devices: watched 0 destroyed 0 alive 0",
        "Handles: unavailable",
        "Playback resources: unavailable",
        "GPU ledger: unavailable",
    ] {
        assert!(text.lines().any(|l| l == line), "{line}\n{text}");
    }
    assert!(!text.contains("Memory pressure: "));
    assert!(text.contains("; rav1g-prewarm=not-requested\n"));
    assert!(text.contains("Memory split: total n/a MiB = video n/a"));
    let failed = Err(0x8004_0154_u32.cast_signed());
    assert_eq!(describe_xbox(failed), "unavailable (0x80040154)");
}

#[test]
fn mem_takes_its_own_words_only() {
    let around = with(app());
    let refused = said(BAD_REQUEST, "only gc=1 is accepted\n");
    for query in ["gc=0", "gc=", "x=1", "gc=1&x=1"] {
        assert_eq!(
            ask(&around, &format!("GET /mem?{query}")),
            refused,
            "{query}"
        );
    }
    assert!(around.media.done.borrow().is_empty());
    let reset = "POST /mem?action=peaks-reset";
    let done = said(OK, "GPU ledger: peaks reset to current bytes\n");
    assert_eq!(ask(&around, reset), done);
    let none = said(OK, "GPU ledger: unavailable\n");
    assert_eq!(ask(&with(FakeMedia::default()), reset), none);
    let usage = said(BAD_REQUEST, "usage: POST /mem?action=peaks-reset\n");
    for query in ["", "?action=x", "?action=peaks-reset&x=1"] {
        assert_eq!(ask(&around, &format!("POST /mem{query}")), usage);
    }
}

#[test]
fn a_level_has_its_name() {
    let name = |level| {
        AppMemory {
            level,
            ..AppMemory::of(0, 0)
        }
        .level_name()
    };
    let names = [0, 1, 2, 3, 7].map(name);
    assert_eq!(names, ["Low", "Medium", "High", "OverLimit", "7"]);
}

#[test]
fn pressure_waits_for_no_other_probe_and_its_release_for_none() {
    let around = with(app());
    let usage = "usage: GET /mem-pressure (what is held) or POST /mem-pressure?cpu=<MiB> | gpu=<MiB> | action=release (MiB 1-4096)\n";
    for line in [
        "GET /mem-pressure?x=1",
        "POST /mem-pressure",
        "POST /mem-pressure?cpu=0",
    ] {
        assert_eq!(ask(&around, line), said(BAD_REQUEST, usage), "{line}");
    }
    let probing = around.media.probes.begin();
    let busy = "a probe or another pressure request is running\n";
    assert_eq!(
        ask(&around, "POST /mem-pressure?cpu=64"),
        said(CONFLICT, busy)
    );
    let (status, text) = ask(&around, "POST /mem-pressure?action=release");
    assert_eq!(status, OK);
    assert!(text.starts_with("released cpu 0.0 MiB in 0 blocks · gpu 0.0 MiB (request)\n"));
    drop(probing);

    let (status, _) = ask(&around, "POST /mem-pressure?cpu=64");
    assert_eq!(status, OK);
    let (_, text) = ask(&around, "GET /mem-pressure");
    assert!(text.starts_with("Memory pressure: held 64.0 MiB (cpu 64.0 MiB in 1 blocks"));
    assert!(around.media.probes.begin().is_some());
    around.media.machine.fails.set(true);
    let failed = said(FAILED, "debug command failed hr=0x80004005\n");
    assert_eq!(ask(&around, "GET /mem-pressure"), failed);
}

#[test]
fn threads_are_looked_at_twice() {
    let around = Fake::default();
    let measured = "window=2.00s threads=1 sum=0.500 cores process=2.000 cores\n0.500 cores  1 threads  name:one\n";
    assert_eq!(ask(&around, "GET /threads?seconds=2"), said(OK, measured));
    let failed = "CreateToolhelp32Snapshot unavailable: 0x80070005\n";
    assert_eq!(ask(&around, "GET /threads"), said(FAILED, failed));
    let usage = said(
        BAD_REQUEST,
        "usage: GET /threads?seconds=1..30 (default 10)\n",
    );
    assert_eq!(ask(&around, "GET /threads?seconds=31"), usage);
}

#[test]
fn the_window_is_measured_for_some_seconds() {
    let around = Fake::default();
    let (status, text) = ask(&around, "GET /ui-delay?seconds=3");
    assert_eq!(status, OK);
    assert!(text.starts_with("ui delay: n=3 median=1.0 "), "{text}");
    let usage = said(
        BAD_REQUEST,
        "usage: GET /ui-delay?seconds=1..30 (default 10)\n",
    );
    assert_eq!(ask(&around, "GET /ui-delay?second=3"), usage);
}
