//! What a plan says about its playback (`PlaybackStats.FromPlan`): how it plays and why, and what the file is.

use serde::{Deserialize, Serialize};

use super::{labels, metadata_id};
use crate::dolby_vision7::requires_base_layer;
use crate::dotnet::{contains_ignore_case, eq_ignore_case, non_empty};
use crate::formatting::version_labels::compact_label;
use crate::models::{FileVersion, PlaybackPlan, PlaybackSource};

/// The decision reason of a plan whose range the client maps itself.
const CLIENT_MANAGED_DYNAMIC_RANGE: &str = "client_managed_dynamic_range";
/// The longest version label a swap names; longer ones are not a readout label.
const MAX_VERSION_LABEL: usize = 40;

#[derive(Deserialize)]
pub struct PlanFactsArgs {
    pub plan: PlaybackPlan,
    /// The mounted transport, when known; else the plan's protocol decides.
    pub is_hls: Option<bool>,
}

#[derive(Debug, Serialize)]
pub struct PlanFacts {
    pub hls: bool,
    pub backend_route: Option<&'static str>,
    pub play_method: Option<&'static str>,
    pub container: Option<String>,
    pub delivery: Option<String>,
    pub notes: Vec<String>,
    pub hdr_mode: String,
    pub decision: Option<String>,
    pub source: Option<String>,
    pub media_bitrate_bps: Option<i64>,
}

/// `versions` are the title's, which the plan's file ids name.
pub fn plan_facts(args: &PlanFactsArgs, versions: &[FileVersion]) -> PlanFacts {
    let plan = &args.plan;
    let delivery = metadata_id(plan.delivery.as_deref());
    let reason = reason(plan);
    let version_swap = version_swap(plan, versions);
    let hls = args.is_hls.unwrap_or_else(|| is_hls(plan, delivery));
    let unknown_route = plan.stream.is_none() && delivery.is_none() && args.is_hls.is_none();
    let recipe = plan.effective_recipe.as_ref();
    let kbps = recipe.and_then(|recipe| recipe.bitrate_kbps);
    let warnings = plan.degradation_warnings.iter().flatten();
    PlanFacts {
        hls,
        // PlayerViewModel.kt uses PlaybackRoute's engine/source names, not the server decision. Windows MediaPlayer is
        // Native Direct for progressive; Bale's engine overrides this with its actual mounted route.
        backend_route: (!unknown_route).then_some(if hls { "HLS" } else { "Native Direct" }),
        play_method: labels::play_method(plan.delivery.as_deref()),
        container: labels::container(plan.source.as_ref().and_then(|s| s.container.as_deref())),
        delivery: labels::delivery(plan.delivery.as_deref()),
        decision: describe_decision(delivery, reason.as_deref(), version_swap.as_deref()),
        // Diagnostics: the reason, the version swap, then the server's warnings (by their codes, never their free text).
        notes: reason
            .into_iter()
            .chain(version_swap)
            .chain(warnings.filter_map(|w| labels::decision_reason(w.code.as_deref())))
            .collect(),
        hdr_mode: hdr_mode(plan),
        source: plan.source.as_ref().and_then(describe_source),
        media_bitrate_bps: kbps
            .filter(|&kbps| kbps > 0)
            .and_then(|kbps| kbps.checked_mul(1000)),
    }
}

/// The decision text without a version swap, which the Info facts show.
pub(super) fn plain_decision(plan: &PlaybackPlan) -> Option<String> {
    let swap = version_swap(plan, &[]);
    let delivery = metadata_id(plan.delivery.as_deref());
    describe_decision(delivery, reason(plan).as_deref(), swap.as_deref())
}

/// "Direct play (above max resolution) · 1080P version instead of 4K".
fn describe_decision(
    delivery: Option<&str>,
    reason: Option<&str>,
    swap: Option<&str>,
) -> Option<String> {
    let decision = delivery.map(|delivery| match delivery {
        "original_http" | "progressive" => "Direct play",
        "server_transcode_hls" => "Transcode",
        _ if contains_ignore_case(Some(delivery), "remux") => "Remux",
        _ => delivery,
    });
    let decision = decision.map(|decision| match reason {
        Some(reason) => format!("{decision} ({reason})"),
        None => decision.to_owned(),
    });
    match (decision, swap) {
        (Some(decision), Some(swap)) => Some(format!("{decision} · {swap}")),
        (decision, swap) => decision.or_else(|| swap.map(str::to_owned)),
    }
}

fn reason(plan: &PlaybackPlan) -> Option<String> {
    let code = plan.decision_reason.as_deref();
    if eq_ignore_case(code, CLIENT_MANAGED_DYNAMIC_RANGE) && requires_base_layer(plan) {
        return Some("Dolby Vision 7 → HDR10 base layer → SDR".to_owned());
    }
    labels::decision_reason(code)
}

/// `delivery` is the plan's checked id.
fn is_hls(plan: &PlaybackPlan, delivery: Option<&str>) -> bool {
    let protocol = plan.stream.as_ref().and_then(|s| s.protocol.as_deref());
    let delivery = delivery.map(str::to_ascii_lowercase);
    eq_ignore_case(protocol, "hls")
        || delivery.is_some_and(|delivery| delivery == "hls" || delivery.ends_with("_hls"))
}

/// The delivered range, else the source's.
fn hdr_mode(plan: &PlaybackPlan) -> String {
    let recipe = plan.effective_recipe.as_ref();
    let source = plan.source.as_ref();
    let range = metadata_id(recipe.and_then(|recipe| recipe.dynamic_range.as_deref()))
        .or_else(|| metadata_id(source.and_then(|source| source.dynamic_range.as_deref())));
    let Some(range) = range else {
        return "SDR".to_owned();
    };
    let name = match range.to_ascii_lowercase().as_str() {
        "sdr" => "SDR",
        "hdr10" => "HDR10",
        "hdr10_plus" | "hdr10+" => "HDR10+",
        "hlg" => "HLG",
        "dolby_vision" | "dv" => "Dolby Vision",
        _ => range,
    };
    name.to_owned()
}

/// "mkv · hevc · Main 10 · 10-bit · 3840x2160 · eac3 6 ch".
fn describe_source(source: &PlaybackSource) -> Option<String> {
    let id = |value: &Option<String>| metadata_id(value.as_deref()).map(str::to_owned);
    let positive = |value: Option<i64>| value.filter(|&value| value > 0);
    let size = positive(source.width).zip(positive(source.height));
    let channels = positive(source.audio_channels).map(|channels| format!("{channels} ch"));
    let audio: Vec<String> = id(&source.audio_codec)
        .into_iter()
        .chain(channels)
        .collect();
    let parts = [
        id(&source.container),
        id(&source.video_codec),
        id(&source.video_profile),
        positive(source.bit_depth).map(|depth| format!("{depth}-bit")),
        size.map(|(width, height)| format!("{width}x{height}")),
        (!audio.is_empty()).then(|| audio.join(" ")),
    ];
    let known: Vec<String> = parts.into_iter().flatten().collect();
    (!known.is_empty()).then(|| known.join(" · "))
}

/// The server may play another file than the one asked for (silo-server's alternate-version fallback, "prefer lower
/// version transcode"). Names both with the Detail readout's labels, "1080P version instead of 4K · DV"; `None` when the
/// plan played the requested file or names none.
fn version_swap(plan: &PlaybackPlan, versions: &[FileVersion]) -> Option<String> {
    let requested = non_empty(plan.requested_media_file_id.as_deref())?;
    let effective = non_empty(plan.effective_media_file_id.as_deref())?;
    if requested == effective {
        return None;
    }
    let names = swap_label(versions, effective).zip(swap_label(versions, requested));
    Some(match names {
        None => "other version played".to_owned(),
        // Two versions can share a readout label (same resolution and range, another codec or cut).
        Some((played, asked)) if played == asked => format!("other {played} version played"),
        Some((played, asked)) => format!("{played} version instead of {asked}"),
    })
}

/// A version's compact label. "Auto" is the label's empty value. A version's resolution is server text, so it is held to
/// the same characters as a plan id, plus the label's own separator.
fn swap_label(versions: &[FileVersion], file_id: &str) -> Option<String> {
    let version = versions
        .iter()
        .find(|version| version.file_id.as_deref() == Some(file_id))?;
    let label = compact_label(version);
    let plain = label.replace(" · ", " ");
    let shown = label != "Auto"
        && label.encode_utf16().count() <= MAX_VERSION_LABEL
        && metadata_id(Some(&plain)).is_some();
    shown.then_some(label)
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::formatting::test_files::files;

    fn facts(plan: Value, versions: Value) -> PlanFacts {
        let args = serde_json::from_value(json!({ "plan": plan, "is_hls": null })).unwrap();
        plan_facts(&args, &files(versions))
    }

    #[test]
    fn a_swap_follows_the_decision_and_its_reason() {
        let facts = facts(
            json!({ "delivery": "original_http", "decision_reason": "quality_device_limit",
                "requested_media_file_id": "1", "effective_media_file_id": " 2 ",
                "degradation_warnings": [{ "code": "st=secret" }, { "code": "Some_code" }] }),
            json!([{ "file_id": "1", "resolution": "4K", "codec_video": "dvhe" }, { "file_id": "2", "resolution": "1080p" }]),
        );
        let swap = "1080P version instead of 4K · DV";
        assert_eq!(
            facts.decision,
            Some(format!("Direct play (above max resolution) · {swap}"))
        );
        assert_eq!(facts.notes, ["above max resolution", swap, "some code"]);
        assert_eq!(
            (facts.hls, facts.backend_route),
            (false, Some("Native Direct"))
        );
    }

    #[test]
    fn unexpected_values_never_reach_the_facts() {
        let secret = "https://example.invalid/?st=secret";
        let facts = facts(
            json!({ "delivery": secret, "decision_reason": secret, "requested_media_file_id": "1",
                "effective_media_file_id": secret, "effective_recipe": { "dynamic_range": secret, "bitrate_kbps": i64::MAX },
                "source": { "container": secret, "video_codec": secret, "video_profile": secret, "audio_codec": secret,
                    "dynamic_range": secret } }),
            json!([{ "file_id": "1", "resolution": secret }, { "file_id": secret, "resolution": secret }]),
        );
        assert!(!serde_json::to_string(&facts).unwrap().contains("secret"));
        assert_eq!(facts.decision.as_deref(), Some("other version played"));
        assert_eq!((facts.source, facts.media_bitrate_bps), (None, None));
    }

    #[test]
    fn the_route_and_the_decision_are_two_things() {
        for (delivery, decision, route) in [
            (
                Some("original_http"),
                Some("Direct play"),
                Some("Native Direct"),
            ),
            (Some("server_remux_hls"), Some("Remux"), Some("HLS")),
            (
                Some("server_remux_progressive"),
                Some("Remux"),
                Some("Native Direct"),
            ),
            (Some("server_transcode_hls"), Some("Transcode"), Some("HLS")),
            (
                Some("progressive"),
                Some("Direct play"),
                Some("Native Direct"),
            ),
            (None, None, None),
        ] {
            let burned = facts(
                json!({ "delivery": delivery, "decision_reason": "subtitle_burn_in_required" }),
                json!([]),
            );
            assert_eq!(burned.backend_route, route);
            let with_reason = decision.map(|d| format!("{d} (subtitles burned in)"));
            assert_eq!(burned.decision, with_reason);
            let plain = facts(json!({ "delivery": delivery }), json!([]));
            assert_eq!(plain.decision.as_deref(), decision);
        }
    }

    #[test]
    fn the_open_stream_outranks_the_plans_word() {
        let plan = json!({ "delivery": "original_http", "stream": { "protocol": "HLS" } });
        for (is_hls, route) in [
            (Value::Null, "HLS"),
            (json!(false), "Native Direct"),
            (json!(true), "HLS"),
        ] {
            let args = json!({ "plan": plan, "is_hls": is_hls });
            let facts = plan_facts(&serde_json::from_value(args).unwrap(), &[]);
            assert_eq!(facts.backend_route, Some(route));
        }
    }

    #[test]
    fn the_source_and_what_is_made_of_it_are_kept_apart() {
        let source = json!({ "container": "mkv", "video_codec": "hevc", "video_profile": "Main 10", "bit_depth": 10,
            "width": 3840, "height": 2160, "audio_codec": "eac3", "audio_channels": 6, "dynamic_range": "hdr10",
            "bitrate_kbps": 50_000 });
        let recipe = json!({ "dynamic_range": "sdr", "bitrate_kbps": 19_000 });
        let made = facts(
            json!({ "source": source, "effective_recipe": recipe }),
            json!([]),
        );
        let described = "mkv · hevc · Main 10 · 10-bit · 3840x2160 · eac3 6 ch";
        assert_eq!(made.source.as_deref(), Some(described));
        assert_eq!(
            (made.hdr_mode.as_str(), made.media_bitrate_bps),
            ("SDR", Some(19_000_000))
        );
        // The source's rate never stands in for the delivered one.
        let original = facts(json!({ "source": source }), json!([]));
        assert_eq!(
            (original.hdr_mode.as_str(), original.media_bitrate_bps),
            ("HDR10", None)
        );

        let nothing = facts(json!({}), json!([]));
        assert_eq!((nothing.source, nothing.decision), (None, None));
        assert_eq!(
            (nothing.backend_route, nothing.hdr_mode.as_str()),
            (None, "SDR")
        );
    }

    #[test]
    fn a_swap_is_named_as_far_as_both_versions_are_known() {
        let versions = json!([
            { "file_id": "1", "resolution": "4K", "codec_video": "dvhe.05.06" },
            { "file_id": "2", "resolution": "1080p", "codec_video": "h264" },
            { "file_id": "3", "resolution": "1080p", "codec_video": "hevc" },
            { "file_id": "unlabelled" }]);
        let swap = |requested: Value, effective: Value| {
            let plan = json!({ "requested_media_file_id": requested, "effective_media_file_id": effective });
            facts(plan, versions.clone()).decision
        };
        let named = swap(json!("1"), json!("2"));
        assert_eq!(named.as_deref(), Some("1080P version instead of 4K · DV"));
        let alike = swap(json!("3"), json!("2"));
        assert_eq!(alike.as_deref(), Some("other 1080P version played"));
        for (requested, effective) in [("1", "missing"), ("missing", "2"), ("1", "unlabelled")] {
            let unknown = swap(json!(requested), json!(effective));
            assert_eq!(unknown.as_deref(), Some("other version played"));
        }
        for (requested, effective) in [
            (json!("2"), json!("2")),
            (json!(" 2"), json!("2 ")),
            (Value::Null, json!("2")),
            (json!(""), json!("2")),
            (json!("1"), Value::Null),
            (json!("1"), json!(" ")),
        ] {
            assert_eq!(swap(requested, effective), None);
        }
    }
}
