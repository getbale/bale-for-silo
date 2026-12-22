//! The output contract for FFmpeg's stage, DV7 base layer and rav1g routes.

use std::collections::{HashMap, HashSet};

use crate::av1_decoder::{OutputFacts, SourceFacts, Verdict, VerdictArgs, output_verdict};
use crate::software_decode::normalize_codec;

pub(super) const RAV1G_OUTPUT_MARK: u128 = 0x6d553633_9287_4856_bc9f_0c23af00e184;

/// The names and Media Foundation GUID spellings accepted by the output policy.
pub(super) fn normalize_subtype(label: String) -> String {
    for (name, hyphenated, compact) in [
        (
            "NV12",
            "3231564e-0000-0010-8000-00aa00389b71",
            "3231564e00000010800000aa00389b71",
        ),
        (
            "P010",
            "30313050-0000-0010-8000-00aa00389b71",
            "3031305000000010800000aa00389b71",
        ),
    ] {
        let trimmed = label.trim();
        let wrapped = trimmed
            .strip_prefix('{')
            .and_then(|value| value.strip_suffix('}'))
            .or_else(|| {
                trimmed
                    .strip_prefix('(')
                    .and_then(|value| value.strip_suffix(')'))
            });
        if label.eq_ignore_ascii_case(name)
            || wrapped.unwrap_or(trimmed).eq_ignore_ascii_case(hyphenated)
            || trimmed.eq_ignore_ascii_case(compact)
            || matches_hex_guid(trimmed, compact)
        {
            return name.into();
        }
    }
    if label.encode_utf16().count() <= 64 {
        label
    } else {
        "other".into()
    }
}

fn matches_hex_guid(value: &str, compact: &str) -> bool {
    if !value.starts_with('{') || !value.ends_with("}}") || !value.contains(',') {
        return false;
    }
    let value: String = value.chars().filter(|ch| !ch.is_whitespace()).collect();
    let Some((head, tail)) = value[1..value.len() - 2].split_once(",{") else {
        return false;
    };
    let mut fields = head.split(',').chain(tail.split(','));
    let mut offset = 0;
    for width in [8, 4, 4, 2, 2, 2, 2, 2, 2, 2, 2] {
        let Some(field) = fields.next() else {
            return false;
        };
        let Some(hex) = field
            .strip_prefix("0x")
            .or_else(|| field.strip_prefix("0X"))
        else {
            return false;
        };
        if u32::from_str_radix(hex, 16).ok()
            != u32::from_str_radix(&compact[offset..offset + width], 16).ok()
        {
            return false;
        }
        offset += width;
    }
    fields.next().is_none()
}

pub(super) struct Stage {
    pub tone_map: bool,
    pub allow_nv12: bool,
    pub nv12_requested: bool,
    pub software: bool,
    pub base_layer: Option<i32>,
}

impl Stage {
    pub fn accepts(
        &self,
        software: bool,
        hardware: bool,
        index: Option<i32>,
        codec: Option<&str>,
        format: &OutputFacts,
    ) -> bool {
        let engine_matches = if self.software { software } else { hardware };
        engine_matches
            && self.base_layer.is_none_or(|base| {
                index == Some(base) && normalize_codec(codec).as_deref() == Some("hevc")
            })
            && if self.tone_map {
                self.is_sdr(format)
            } else {
                is_hdr10(format)
            }
    }

    fn is_sdr(&self, format: &OutputFacts) -> bool {
        // Without P010 support the stage always writes NV12. Otherwise the mark distinguishes
        // stage output from a fallback carrying the container's (possibly BT.709) tags.
        let depth = match format.subtype.as_deref() {
            Some("NV12") => self.allow_nv12 || (self.nv12_requested && format.tone_map_mark),
            Some("P010") => format.tone_map_mark,
            _ => false,
        };
        depth
            && format.primaries == Some(2)
            && format.transfer == Some(5)
            && format.matrix == Some(1)
            && format.range == Some(2)
    }
}

fn is_hdr10(format: &OutputFacts) -> bool {
    format.subtype.as_deref() == Some("P010")
        && format.primaries == Some(9)
        && format.transfer == Some(15)
        && format.matrix == Some(4)
        && format.range == Some(2)
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Decision {
    Pass,
    Reject { report: bool },
}

pub(super) struct GuardState<T> {
    failed: bool,
    non_video: Vec<(usize, T)>,
}

impl<T> Default for GuardState<T> {
    fn default() -> Self {
        Self {
            failed: false,
            non_video: Vec::new(),
        }
    }
}

impl<T> GuardState<T> {
    pub fn knows_non_video(&self, identity: usize) -> bool {
        self.non_video.iter().any(|(known, _)| *known == identity)
    }

    pub fn remember_non_video(&mut self, identity: usize, descriptor: T) {
        if self.non_video.len() < 16 && !self.knows_non_video(identity) {
            self.non_video.push((identity, descriptor));
        }
    }

    pub fn failed(&self) -> bool {
        self.failed
    }

    pub fn decide<E>(&mut self, checked: Result<bool, E>) -> Decision {
        if !self.failed && matches!(checked, Ok(true)) {
            Decision::Pass
        } else {
            let report = !self.failed;
            self.failed = true;
            Decision::Reject { report }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(super) enum VerdictKind {
    Direct = 1,
    Stage = 2,
    Dav1d = 3,
    Reject = 4,
}

pub(super) struct Rav1g {
    pub source: SourceFacts,
    pub sdr_display: bool,
    pub allow_nv12_stage: bool,
    pub nv12_requested: bool,
    pub gpu_engine: Option<bool>,
    verdicts: HashMap<OutputFacts, Verdict>,
    logged: HashSet<(String, Option<String>, Option<String>)>,
}

impl Rav1g {
    pub fn new(
        source: SourceFacts,
        sdr_display: bool,
        allow_nv12_stage: bool,
        nv12_requested: bool,
    ) -> Self {
        Self {
            source,
            sdr_display,
            allow_nv12_stage,
            nv12_requested,
            gpu_engine: None,
            verdicts: HashMap::new(),
            logged: HashSet::new(),
        }
    }

    pub fn observe_engine(&mut self, hardware: Option<bool>) {
        self.gpu_engine = hardware.or(self.gpu_engine);
    }

    pub fn check(&mut self, output: OutputFacts) -> (VerdictKind, Option<String>) {
        if let Some(verdict) = self.verdicts.get(&output) {
            return (verdict_kind(verdict), None);
        }
        let args = VerdictArgs {
            source: self.source.clone(),
            output,
            sdr_display: self.sdr_display,
            allow_nv12_stage: self.allow_nv12_stage,
            nv12_requested: self.nv12_requested,
        };
        let verdict = output_verdict(&args);
        let kind = verdict_kind(&verdict);
        let log = self
            .logged
            .insert((
                verdict.kind.clone(),
                verdict.reason.clone(),
                args.output.subtype.clone(),
            ))
            .then(|| {
                let subtype = args.output.subtype.as_deref().unwrap_or_default();
                if kind == VerdictKind::Dav1d {
                    format!(
                        "player: rav1g output unmarked ({subtype}); the open fell back to dav1d"
                    )
                } else {
                    let label = &verdict.kind;
                    match &verdict.reason {
                        Some(reason) => {
                            format!("player: rav1g output {label} ({subtype}, {reason})")
                        }
                        None => format!("player: rav1g output {label} ({subtype})"),
                    }
                }
            });
        self.verdicts.insert(args.output, verdict);
        (kind, log)
    }
}

fn verdict_kind(verdict: &Verdict) -> VerdictKind {
    match verdict.kind.as_str() {
        "direct" => VerdictKind::Direct,
        "stage" => VerdictKind::Stage,
        "dav1d" => VerdictKind::Dav1d,
        _ => VerdictKind::Reject,
    }
}

#[cfg(test)]
#[path = "video_output_guard_tests.rs"]
mod tests;
