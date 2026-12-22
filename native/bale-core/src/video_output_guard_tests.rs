use super::*;
use std::rc::Rc;

fn stage() -> Stage {
    Stage {
        tone_map: true,
        allow_nv12: false,
        nv12_requested: false,
        software: false,
        base_layer: None,
    }
}

fn sdr() -> OutputFacts {
    OutputFacts {
        subtype: Some("P010".into()),
        tone_map_mark: true,
        primaries: Some(2),
        transfer: Some(5),
        matrix: Some(1),
        range: Some(2),
        ..OutputFacts::default()
    }
}

fn hdr() -> OutputFacts {
    OutputFacts {
        primaries: Some(9),
        transfer: Some(15),
        matrix: Some(4),
        tone_map_mark: false,
        ..sdr()
    }
}

fn without_colour_fields(format: &OutputFacts) -> [OutputFacts; 4] {
    [
        OutputFacts {
            primaries: None,
            ..format.clone()
        },
        OutputFacts {
            transfer: None,
            ..format.clone()
        },
        OutputFacts {
            matrix: None,
            ..format.clone()
        },
        OutputFacts {
            range: None,
            ..format.clone()
        },
    ]
}

fn mount(state: &mut GuardState<()>, accepts: bool) -> Decision {
    state.decide(Ok::<_, ()>(accepts))
}

#[test]
fn declined_stage_rejects_before_presenting_and_latches() {
    let mut state = GuardState::default();
    let stage = stage();
    let mut format = sdr();
    state.remember_non_video(1, ());
    assert!(state.knows_non_video(1));
    assert_eq!(
        mount(&mut state, stage.accepts(false, true, None, None, &format)),
        Decision::Pass
    );
    format.tone_map_mark = false;
    assert_eq!(
        mount(&mut state, stage.accepts(false, true, None, None, &format)),
        Decision::Reject { report: true }
    );
    assert!(state.failed());
    assert_eq!(
        mount(&mut state, stage.accepts(false, true, None, None, &sdr())),
        Decision::Reject { report: false }
    );
}

#[test]
fn non_video_cache_holds_only_sixteen_descriptors_and_releases_them_on_drop() {
    let mut state = GuardState::default();
    let descriptors: Vec<_> = (0..240).map(Rc::new).collect();
    for (id, descriptor) in descriptors.iter().enumerate() {
        state.remember_non_video(id, Rc::clone(descriptor));
        assert_eq!(state.knows_non_video(id), id < 16);
        assert_eq!(Rc::strong_count(descriptor), if id < 16 { 2 } else { 1 });
    }
    assert!(!state.failed());
    drop(state);
    assert!(descriptors.iter().all(|desc| Rc::strong_count(desc) == 1));
}

#[test]
fn read_error_rejects_and_reports_only_once() {
    let mut state = GuardState::<()>::default();
    assert_eq!(
        state.decide(Err("unreadable")),
        Decision::Reject { report: true }
    );
    assert_eq!(
        state.decide(Err("unreadable")),
        Decision::Reject { report: false }
    );
    assert_eq!(mount(&mut state, true), Decision::Reject { report: false });
}

#[test]
fn eight_bit_stage_output_requires_p010_unavailability() {
    let mut format = sdr();
    format.subtype = Some("NV12".into());
    assert!(!stage().is_sdr(&format));
    let without_p010 = Stage {
        allow_nv12: true,
        ..stage()
    };
    assert!(without_p010.is_sdr(&format));
    format.tone_map_mark = false;
    assert!(without_p010.is_sdr(&format));
}

#[test]
fn requested_eight_bit_stage_output_requires_the_mark_and_sdr_colour() {
    let requested = Stage {
        nv12_requested: true,
        ..stage()
    };
    let mut format = OutputFacts {
        subtype: Some("NV12".into()),
        ..sdr()
    };
    assert!(requested.is_sdr(&format));
    assert!(!stage().is_sdr(&format));
    assert_eq!(
        mount(
            &mut GuardState::default(),
            requested.accepts(false, true, None, None, &format)
        ),
        Decision::Pass
    );
    assert_eq!(
        mount(
            &mut GuardState::default(),
            stage().accepts(false, true, None, None, &format)
        ),
        Decision::Reject { report: true }
    );
    format.tone_map_mark = false;
    assert!(!requested.is_sdr(&format));
    format.tone_map_mark = true;
    format.transfer = Some(15);
    assert!(!requested.is_sdr(&format));
    assert!(requested.is_sdr(&sdr()));
}

#[test]
fn ten_bit_sdr_requires_the_tone_mapped_mark() {
    let mut format = sdr();
    for mark in [false, true, false] {
        format.tone_map_mark = mark;
        assert_eq!(stage().is_sdr(&format), mark);
    }
    format.tone_map_mark = true;
    format.transfer = Some(15);
    assert!(!stage().is_sdr(&format));
}

#[test]
fn sdr_requires_all_colour_attributes_and_the_live_decoder() {
    let hardware = stage();
    let format = sdr();
    assert!(hardware.is_sdr(&format));
    for missing in without_colour_fields(&format) {
        assert!(!hardware.is_sdr(&missing));
    }
    assert!(!hardware.is_sdr(&OutputFacts {
        tone_map_mark: false,
        ..format.clone()
    }));
    let mut state = GuardState::default();
    assert_eq!(
        mount(
            &mut state,
            hardware.accepts(false, true, None, None, &format)
        ),
        Decision::Pass
    );
    assert_eq!(
        mount(
            &mut state,
            hardware.accepts(true, false, None, None, &format)
        ),
        Decision::Reject { report: true }
    );
}

#[test]
fn dv7_rejects_enhancement_streams_and_decoder_fallback() {
    for tone_map in [false, true] {
        let rule = Stage {
            tone_map,
            base_layer: Some(0),
            ..stage()
        };
        let format = if tone_map { sdr() } else { hdr() };
        let mut state = GuardState::default();
        assert_eq!(
            mount(
                &mut state,
                rule.accepts(false, true, Some(0), Some(" H.265 "), &format)
            ),
            Decision::Pass
        );
        assert_eq!(
            mount(
                &mut state,
                rule.accepts(false, true, Some(1), Some("hevc"), &format)
            ),
            Decision::Reject { report: true }
        );
        assert_eq!(
            mount(
                &mut state,
                rule.accepts(false, true, Some(0), Some("hevc"), &format)
            ),
            Decision::Reject { report: false }
        );
        assert_eq!(
            mount(
                &mut GuardState::default(),
                rule.accepts(true, false, Some(0), Some("hevc"), &format)
            ),
            Decision::Reject { report: true }
        );
        assert!(!rule.accepts(false, true, Some(0), Some("av1"), &format));
    }
}

#[test]
fn hdr_requires_p010_pq_bt2020_and_limited_range() {
    let mut format = hdr();
    assert!(is_hdr10(&format));
    for missing in without_colour_fields(&format) {
        assert!(!is_hdr10(&missing));
    }
    for subtype in [
        "30313050-0000-0010-8000-00aa00389b71",
        "{30313050-0000-0010-8000-00AA00389B71}",
        "(30313050-0000-0010-8000-00aa00389b71)",
        "3031305000000010800000aa00389b71",
        "{0x30313050,0x0000,0x0010,{0x80,0x00,0x00,0xaa,0x00,0x38,0x9b,0x71}}",
    ] {
        format.subtype = Some(normalize_subtype(subtype.into()));
        assert!(is_hdr10(&format));
    }
    format.subtype = Some("NV12".into());
    assert!(!is_hdr10(&format));
    let rule = Stage {
        tone_map: false,
        base_layer: Some(0),
        ..stage()
    };
    assert!(!rule.accepts(false, true, Some(0), Some("hevc"), &format));
}

#[test]
fn software_stage_requires_software_frames_with_marked_output() {
    let rule = Stage {
        software: true,
        ..stage()
    };
    assert!(rule.accepts(true, false, None, None, &sdr()));
    assert!(!rule.accepts(
        true,
        false,
        None,
        None,
        &OutputFacts {
            tone_map_mark: false,
            ..sdr()
        }
    ));
    assert!(!rule.accepts(false, true, None, None, &sdr()));
    assert!(!stage().accepts(true, false, None, None, &sdr()));
}

#[test]
fn software_dv7_rejects_an_enhancement_layer_after_accepting_the_base_layer() {
    for tone_map in [false, true] {
        let rule = Stage {
            software: true,
            tone_map,
            base_layer: Some(0),
            ..stage()
        };
        let format = if tone_map { sdr() } else { hdr() };
        let mut state = GuardState::default();
        assert_eq!(
            mount(
                &mut state,
                rule.accepts(true, false, Some(0), Some("hevc"), &format)
            ),
            Decision::Pass
        );
        assert_eq!(
            mount(
                &mut state,
                rule.accepts(true, false, Some(2), Some("hevc"), &format)
            ),
            Decision::Reject { report: true }
        );
    }
}

fn rav1g(depth: i64, requested: bool) -> Rav1g {
    Rav1g::new(
        SourceFacts {
            bit_depth: Some(depth),
            primaries: Some(2),
            transfer: Some(5),
            matrix: Some(1),
            frame_rate: None,
        },
        true,
        false,
        requested,
    )
}

fn direct(subtype: &str) -> OutputFacts {
    OutputFacts {
        subtype: Some(subtype.into()),
        rav1g_mark: true,
        tone_map_mark: false,
        ..sdr()
    }
}

#[test]
fn rav1g_direct_accepts_source_depth_and_rejects_nv12_for_ten_bit() {
    let mut rule = rav1g(10, false);
    let mut state = GuardState::default();
    rule.observe_engine(Some(true));
    let (verdict, _) = rule.check(direct("P010"));
    assert_eq!(verdict, VerdictKind::Direct);
    assert_eq!(rule.gpu_engine, Some(true));
    assert_eq!(
        mount(&mut state, verdict != VerdictKind::Reject),
        Decision::Pass
    );
    let (verdict, _) = rule.check(direct("NV12"));
    assert_eq!(verdict, VerdictKind::Reject);
    assert_eq!(
        mount(&mut state, verdict != VerdictKind::Reject),
        Decision::Reject { report: true }
    );
}

#[test]
fn rav1g_accepts_marked_nv12_when_eight_bits_were_requested() {
    let format = OutputFacts {
        subtype: Some("NV12".into()),
        ..sdr()
    };
    let (verdict, _) = rav1g(10, true).check(format.clone());
    assert_eq!(verdict, VerdictKind::Stage);
    assert_eq!(
        mount(&mut GuardState::default(), verdict != VerdictKind::Reject),
        Decision::Pass
    );
    let (verdict, _) = rav1g(10, false).check(format);
    assert_eq!(verdict, VerdictKind::Reject);
    assert_eq!(
        mount(&mut GuardState::default(), verdict != VerdictKind::Reject),
        Decision::Reject { report: true }
    );
}

#[test]
fn rav1g_accepts_stage_and_unmarked_dav1d_output() {
    let mut rule = rav1g(8, false);
    let mut state = GuardState::default();
    rule.observe_engine(Some(false));
    let (verdict, log) = rule.check(OutputFacts {
        tone_map_mark: false,
        subtype: Some("NV12".into()),
        ..sdr()
    });
    assert_eq!(verdict, VerdictKind::Dav1d);
    assert_eq!(
        log.as_deref(),
        Some("player: rav1g output unmarked (NV12); the open fell back to dav1d")
    );
    assert_eq!(rule.gpu_engine, Some(false));
    assert_eq!(
        mount(&mut state, verdict != VerdictKind::Reject),
        Decision::Pass
    );
    assert_eq!(rule.check(sdr()).0, VerdictKind::Stage);
    assert_eq!(mount(&mut state, true), Decision::Pass);
}

#[test]
fn rav1g_caches_each_distinct_facts_and_logs_each_distinct_verdict() {
    let mut rule = rav1g(10, false);
    let first = OutputFacts {
        tone_map_mark: false,
        ..sdr()
    };
    let second = OutputFacts {
        subtype: Some("NV12".into()),
        matrix: None,
        ..first.clone()
    };
    let third = sdr();
    assert!(rule.check(first.clone()).1.is_some());
    assert_eq!(rule.check(second), (VerdictKind::Dav1d, None));
    assert_eq!(
        rule.check(third).1.as_deref(),
        Some("player: rav1g output stage (P010)")
    );
    let direct = direct("P010");
    assert_eq!(rule.check(direct.clone()).0, VerdictKind::Direct);
    // A fresh computation with the changed source depth would reject these same output facts.
    rule.source.bit_depth = Some(8);
    assert_eq!(rule.check(direct), (VerdictKind::Direct, None));
    assert_eq!(rule.check(first), (VerdictKind::Dav1d, None));
    assert_eq!(rule.verdicts.len(), 4);
    assert_eq!(rule.logged.len(), 3);
}

#[test]
fn rav1g_output_mark_matches_the_wrapper_guid() {
    assert_eq!(
        RAV1G_OUTPUT_MARK.to_be_bytes(),
        [
            0x6d, 0x55, 0x36, 0x33, 0x92, 0x87, 0x48, 0x56, 0xbc, 0x9f, 0x0c, 0x23, 0xaf, 0x00,
            0xe1, 0x84
        ]
    );
}
