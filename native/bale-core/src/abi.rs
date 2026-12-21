//! The C ABI: `bale_core_abi_version`, `bale_core_call` and `bale_core_free`.

use std::panic::{AssertUnwindSafe, catch_unwind};

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::request_presentation;

/// Bumped whenever an export's signature or meaning changes; C# refuses a mismatched library.
/// Adding a function name to [`dispatch`] is not an ABI change.
pub const ABI_VERSION: u32 = 2;

/// The result buffer holds the function's JSON result.
pub const CALL_OK: i32 = 0;
/// The result buffer holds a JSON string describing the failure (unknown name, bad JSON, panic).
pub const CALL_FAILED: i32 = 1;
/// A pointer argument was null or the name was not UTF-8; nothing was written.
pub const CALL_INVALID_ARGUMENT: i32 = -1;

#[unsafe(no_mangle)]
pub extern "C" fn bale_core_abi_version() -> u32 {
    ABI_VERSION
}

/// Runs the function `name` on the JSON argument `input` and hands back a buffer the caller must
/// release with [`bale_core_free`] (on [`CALL_OK`] and [`CALL_FAILED`]).
///
/// # Safety
///
/// `name` and `input` must point to `name_len` and `input_len` readable bytes (either may be
/// dangling when its length is 0), and `output` and `output_len` must be valid for writes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_call(
    name: *const u8,
    name_len: usize,
    input: *const u8,
    input_len: usize,
    output: *mut *mut u8,
    output_len: *mut usize,
) -> i32 {
    if output.is_null() || output_len.is_null() {
        return CALL_INVALID_ARGUMENT;
    }
    // SAFETY: the caller guarantees both ranges are readable; a zero length never reads.
    let (name, input) = unsafe { (bytes(name, name_len), bytes(input, input_len)) };
    let (Some(name), Some(input)) = (name, input) else {
        return CALL_INVALID_ARGUMENT;
    };
    let Ok(name) = std::str::from_utf8(name) else {
        return CALL_INVALID_ARGUMENT;
    };
    let (status, body) = match call(name, input) {
        Ok(body) => (CALL_OK, body),
        Err(message) => (CALL_FAILED, error_body(&message)),
    };
    let len = body.len();
    let body = Box::into_raw(body.into_boxed_slice());
    // SAFETY: checked non-null above; the caller guarantees they are writable.
    unsafe {
        *output_len = len;
        *output = body.cast();
    }
    status
}

/// Releases a buffer returned by [`bale_core_call`]. A null pointer is ignored.
///
/// # Safety
///
/// `buffer` and `len` must be exactly what one `bale_core_call` returned, released once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_free(buffer: *mut u8, len: usize) {
    if buffer.is_null() {
        return;
    }
    // SAFETY: the caller hands back a boxed slice this library leaked, exactly once.
    drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(buffer, len)) });
}

/// Runs one call, turning a panic into an error so it never unwinds into C#.
pub fn call(name: &str, input: &[u8]) -> Result<Vec<u8>, String> {
    catch_unwind(AssertUnwindSafe(|| dispatch(name, input)))
        .unwrap_or_else(|_| Err(format!("{name} panicked")))
}

fn dispatch(name: &str, input: &[u8]) -> Result<Vec<u8>, String> {
    use crate::models::{
        Checked, DeviceCapabilities, DisplayMode, FileVersion, HdrCapabilities, PlaybackPlan,
    };
    use crate::{
        audio_selection, buffering, card_overlay, catalog_browse, connection_settings, display,
        dolby_vision7, evidence, formatting, hardware, home_sections, language, reanchor, route,
        saved_servers, software_decode, subtitles, tone_map, track_preferences, version_notice,
    };
    use serde::Deserialize;

    #[derive(Deserialize)]
    struct VideoSupported {
        avx2: bool,
        device_form: Option<String>,
    }
    #[derive(Deserialize)]
    struct AudioTrack {
        selected_ordinal: Option<i64>,
        stream_indices: Vec<i32>,
        expected_audio_count: Option<i32>,
    }
    #[derive(Deserialize)]
    struct Child {
        base: String,
        reference: String,
        server: String,
    }
    #[derive(Deserialize)]
    struct CanManage {
        version: FileVersion,
        device: DeviceCapabilities,
    }
    #[derive(Deserialize)]
    struct Downscale {
        video_width: i64,
        video_height: i64,
        display_width: i64,
        display_height: i64,
    }
    #[derive(Deserialize)]
    struct Version {
        version: FileVersion,
    }
    #[derive(Deserialize)]
    struct Decodes {
        version: FileVersion,
        claims: Vec<crate::models::DecodeClaim>,
    }
    #[derive(Deserialize)]
    struct ToneMap {
        plan: PlaybackPlan,
        sdr_output: bool,
        versions: Option<Vec<FileVersion>>,
        #[serde(default)]
        hls_through_ffmpeg: bool,
    }
    #[derive(Deserialize)]
    struct BaseLayer {
        stream_indices: Vec<i32>,
        expected_video_count: Option<i32>,
    }
    #[derive(Deserialize)]
    struct FromModes {
        read_succeeded: bool,
        modes: Vec<DisplayMode>,
    }
    #[derive(Deserialize)]
    struct Plan {
        plan: PlaybackPlan,
    }
    #[derive(Deserialize)]
    struct Sizes {
        sizes: Vec<hardware::AcceptedSize>,
    }
    #[derive(Deserialize)]
    struct VideoDecodeArgs {
        hardware: Option<hardware::Limits>,
        rav1g: bool,
    }
    #[derive(Deserialize)]
    struct Hardware {
        hardware: Option<hardware::Limits>,
        rav1g: bool,
    }
    #[derive(Deserialize)]
    struct AudioSelection {
        plan_index: Option<i64>,
        catalog: Option<Vec<audio_selection::CatalogTrack>>,
        mounted: Vec<audio_selection::MountedTrack>,
        ffmpeg: bool,
    }
    #[derive(Deserialize)]
    struct SubtitleFormat {
        format: Option<String>,
        mime_type: Option<String>,
    }
    #[derive(Deserialize)]
    struct FormatArgs {
        #[serde(deserialize_with = "crate::dotnet::double")]
        value: f64,
        decimals: usize,
    }
    #[derive(Deserialize)]
    struct Hdr10Mode {
        current: DisplayMode,
        modes: Vec<DisplayMode>,
    }

    #[derive(Deserialize)]
    struct BufferingPlan {
        plan: buffering::Plan,
    }

    match name {
        "buffering.lower_rung" => with_json(name, input, |a: BufferingPlan| {
            buffering::lower_rung_index(&a.plan)
        }),
        "buffering.step_down_estimate" => with_json(name, input, buffering::step_down_estimate),
        "software_decode.normalize_codec" => with_json(name, input, |codec: Option<String>| {
            software_decode::normalize_codec(codec.as_deref())
        }),
        "software_decode.lists" => with_json(name, input, |(): ()| software_decode::lists()),
        "software_decode.video_supported" => with_json(name, input, |a: VideoSupported| {
            software_decode::software_video_supported(a.avx2, a.device_form.as_deref())
        }),
        "software_decode.filter_device" => with_json(name, input, software_decode::filter_device),
        "software_decode.video_decoders_allowed" => {
            with_json(name, input, software_decode::video_decoders_allowed)
        }
        "software_decode.without_failed_fallbacks" => {
            with_json(name, input, software_decode::without_failed_fallbacks)
        }
        "evidence.hardware_preference_decode" => {
            with_json(name, input, |(): ()| evidence::hardware_preference_decode())
        }
        "evidence.baseline" => with_json(name, input, |(): ()| evidence::baseline()),
        "evidence.embedded_bitmap_subtitle_codecs" => with_json(name, input, |(): ()| {
            evidence::EMBEDDED_BITMAP_SUBTITLE_CODECS
        }),
        "evidence.for_hardware" => with_json(name, input, |a: Hardware| {
            evidence::for_hardware(a.hardware.as_ref(), a.rav1g)
        }),
        "evidence.video_decode" => with_json(name, input, |a: VideoDecodeArgs| {
            evidence::video_decode(a.hardware.as_ref(), a.rav1g)
        }),
        "language.subtitle_language_key" => with_json(name, input, |v: Option<String>| {
            language::subtitle_language_key(v.as_deref())
        }),
        "audio_selection.resolve_index" => with_json(name, input, |a: AudioSelection| {
            audio_selection::Outcome::from(audio_selection::resolve_index(
                a.plan_index,
                a.catalog.as_deref(),
                &a.mounted,
                a.ffmpeg,
            ))
        }),
        "version_notice.describe" => with_json(name, input, |a: version_notice::DescribeArgs| {
            version_notice::describe(&a)
        }),
        "subtitles.resolve_embedded" => {
            with_json(name, input, |a: Plan| subtitles::resolve_embedded(&a.plan))
        }
        "subtitles.format" => with_json(name, input, |a: SubtitleFormat| {
            subtitles::format(a.format.as_deref(), a.mime_type.as_deref())
        }),
        "reanchor.matches" => with_json(name, input, |a: reanchor::MatchesArgs| {
            reanchor::matches(&a)
        }),
        // Test hook: BaleCoreNativeTests checks the formatter against double.ToString.
        "dotnet.format_fixed" => with_json(name, input, |a: FormatArgs| {
            crate::dotnet::format_fixed(a.value, a.decimals.min(6))
        }),
        "formatting.resolution_rank" => with_json(name, input, |v: Option<String>| {
            formatting::resolution_rank(v.as_deref())
        }),
        "formatting.decodes" => with_json(name, input, |a: Decodes| {
            formatting::decodes(&a.version, &a.claims)
        }),
        "formatting.is_dolby_vision" => with_json(name, input, |a: Version| {
            formatting::is_dolby_vision(&a.version)
        }),
        "formatting.select_version" => with_json(name, input, |a: formatting::SelectArgs| {
            formatting::select_version(&a)
        }),
        "formatting.playback_editions" => with_json(name, input, |a: formatting::EditionsArgs| {
            formatting::playback_editions(&a.versions, &a.variants)
        }),
        // Slice 26: the Detail page's playback labels and menus.
        "language.culture_codes" => with_json(name, input, |tags: Vec<String>| {
            tags.iter()
                .map(|tag| language::culture_codes(tag))
                .collect::<Vec<_>>()
        }),
        "formatting.version_labels" => with_json(name, input, |a: Version| {
            formatting::version_labels::version_labels(&a.version)
        }),
        "formatting.landing_parts" => {
            with_json(name, input, |a: formatting::version_labels::LandingArgs| {
                formatting::version_labels::landing_parts(&a)
            })
        }
        "formatting.audio_value" => with_json(
            name,
            input,
            |a: formatting::track_labels::AudioValueArgs| formatting::track_labels::audio_value(&a),
        ),
        "formatting.subtitle_value" => with_json(
            name,
            input,
            |a: formatting::track_labels::SubtitleValueArgs| {
                formatting::track_labels::subtitle_value(&a)
            },
        ),
        "formatting.auto_subtitle" => with_json(
            name,
            input,
            |a: formatting::auto_subtitle::AutoSubtitleArgs| {
                formatting::auto_subtitle::auto_subtitle(&a)
            },
        ),
        "formatting.subtitle_after_version_pick" => with_json(
            name,
            input,
            |a: formatting::auto_subtitle::VersionPickArgs| {
                formatting::auto_subtitle::subtitle_index_after_version_pick(&a)
            },
        ),
        "formatting.selector_menu" => {
            with_json(name, input, |a: formatting::options::SelectorArgs| {
                formatting::options::selector_menu(&a)
            })
        }
        "formatting.selector_states" => with_json(name, input, |a: formatting::SelectArgs| {
            formatting::options::selector_states(&a)
        }),
        "formatting.summary" => with_json(name, input, |a: formatting::summary::SummaryArgs| {
            formatting::summary::summary(&a)
        }),
        "formatting.subtitle_launch_index" => {
            with_json(name, input, |a: formatting::summary::SummaryArgs| {
                formatting::summary::subtitle_launch_index(&a)
            })
        }
        "tracks.combined_subtitle_indexes" => with_json(
            name,
            input,
            |tracks: Vec<crate::models::VersionSubtitleTrack>| {
                track_preferences::combined_subtitle_selection_indexes(&tracks)
            },
        ),
        // Test hook: RustPortDetailLabelsDifferentialTests checks it against string.ToUpperInvariant.
        "dotnet.upper" => with_json(name, input, |v: String| crate::dotnet::upper(&v)),
        // Test hook. The bit pattern, because serde_json writes a non-finite double as null.
        "dotnet.parse_float" => with_json(name, input, |v: String| {
            crate::dotnet::parse_float(&v).map(f64::to_bits)
        }),
        // Debug only (bale-debug.sh fetchbench, rusthttp): the Rust HTTP probes.
        #[cfg(feature = "debug-probes")]
        "http_probe.fetch_pattern" => with_json(name, input, |a: crate::http_probe::FetchArgs| {
            crate::http_probe::fetch_pattern(&a)
        }),
        #[cfg(feature = "debug-probes")]
        "http_probe.run" => with_json(name, input, |a: crate::http_probe::ProbeArgs| {
            crate::http_probe::probe(&a)
        }),
        "route.decide" => with_json(name, input, route::decide),
        "engine_output.decide" => with_json(name, input, |a: crate::engine_output::DecideArgs| {
            crate::engine_output::decide(&a)
        }),
        "av1_decoder.route" => with_json(name, input, |a: crate::av1_decoder::RouteArgs| {
            crate::av1_decoder::route(&a)
        }),
        "av1_decoder.output_verdict" => {
            with_json(name, input, |a: crate::av1_decoder::VerdictArgs| {
                crate::av1_decoder::output_verdict(&a)
            })
        }
        "av1_decoder.remount_on_dav1d" => {
            with_json(name, input, |a: crate::av1_decoder::RemountArgs| {
                crate::av1_decoder::remount_on_dav1d(&a)
            })
        }
        "av1_decoder.parse_log" => with_json(name, input, |line: String| {
            crate::av1_decoder::parse_log(&line)
        }),
        "av1_decoder.describe" => with_json(name, input, |a: crate::av1_decoder::DescribeArgs| {
            crate::av1_decoder::describe(&a)
        }),
        "av1_decoder.library_status" => {
            with_json(name, input, |a: crate::av1_decoder::LibraryArgs| {
                crate::av1_decoder::library_status(&a)
            })
        }
        "av1_decoder.library_exports" => {
            with_json(name, input, |(): ()| crate::av1_decoder::LIBRARY_EXPORTS)
        }
        "av1_decoder.library_abi_version" => with_json(name, input, |(): ()| {
            crate::av1_decoder::LIBRARY_ABI_VERSION
        }),
        "av1_decoder.prewarm_supported" => with_json(name, input, |v: String| {
            crate::av1_decoder::prewarm_supported(&v)
        }),
        "av1_decoder.prewarm_result" => with_json(name, input, |code: i32| {
            crate::av1_decoder::prewarm_result(code)
        }),
        "av1_decoder.prewarm_prepare_supported" => with_json(name, input, |v: String| {
            crate::av1_decoder::prewarm_prepare_supported(&v)
        }),
        "av1_decoder.prewarm_prepare" => {
            with_json(name, input, |a: crate::av1_decoder::PrepareArgs| {
                crate::av1_decoder::prewarm_prepare(&a)
            })
        }
        "av1_decoder.prewarm_candidate" => {
            with_json(name, input, |a: crate::av1_decoder::PrewarmArgs| {
                crate::av1_decoder::prewarm_candidate(&a)
            })
        }
        "route.is_matroska" => with_json(name, input, |c: Option<String>| {
            route::is_matroska(c.as_deref())
        }),
        "route.audio_track_index" => with_json(name, input, |a: AudioTrack| {
            Checked::from(route::audio_track_index(
                a.selected_ordinal,
                &a.stream_indices,
                a.expected_audio_count,
            ))
        }),
        // Test hook: the HLS reader's child-URI rule against PlaybackMediaUrl.IsAllowedChild.
        "hls.resolve_child" => with_json(name, input, |c: Child| {
            crate::hls::resolve_child(&c.base, &c.reference, &c.server)
        }),
        "tone_map.has_hdr_output" => with_json(name, input, |h: HdrCapabilities| {
            tone_map::has_hdr_output(&h)
        }),
        "tone_map.wrapper_supported" => {
            with_json(name, input, |v: String| tone_map::wrapper_supported(&v))
        }
        "tone_map.downscale_wrapper_supported" => with_json(name, input, |v: String| {
            tone_map::downscale_wrapper_supported(&v)
        }),
        "tone_map.sdr_downscale_wrapper_supported" => with_json(name, input, |v: String| {
            tone_map::sdr_downscale_wrapper_supported(&v)
        }),
        "tone_map.software_stage_wrapper_supported" => with_json(name, input, |v: String| {
            tone_map::software_stage_wrapper_supported(&v)
        }),
        "tone_map.downscale_to_display" => with_json(name, input, |a: Downscale| {
            tone_map::downscale_to_display(
                a.video_width,
                a.video_height,
                a.display_width,
                a.display_height,
            )
        }),
        "tone_map.can_manage" => with_json(name, input, |a: CanManage| {
            tone_map::can_manage(&a.version, &a.device)
        }),
        "tone_map.requires_tone_map" => with_json(name, input, |a: ToneMap| {
            tone_map::requires_tone_map(
                &a.plan,
                a.sdr_output,
                a.versions.as_deref(),
                a.hls_through_ffmpeg,
            )
        }),
        "dolby_vision7.requires_base_layer" => with_json(name, input, |a: Plan| {
            dolby_vision7::requires_base_layer(&a.plan)
        }),
        "dolby_vision7.validate_plan" => with_json(name, input, |a: Plan| {
            Checked::from(dolby_vision7::validate_plan(&a.plan))
        }),
        "dolby_vision7.base_layer_track_index" => with_json(name, input, |a: BaseLayer| {
            Checked::from(dolby_vision7::base_layer_track_index(
                &a.stream_indices,
                a.expected_video_count,
            ))
        }),
        "display.from_modes" => with_json(name, input, |a: FromModes| {
            display::from_modes(a.read_succeeded, &a.modes)
        }),
        "display.pick_hdr10_mode" => with_json(name, input, |a: Hdr10Mode| {
            display::pick_hdr10_mode(&a.current, &a.modes)
        }),
        "display.requires_hdr10" => {
            with_json(name, input, |a: Plan| display::requires_hdr10(&a.plan))
        }
        "display.pick_mode" => with_json(name, input, |a: display::PickModeArgs| {
            display::pick_mode(&a)
        }),
        // Debug only (bale-debug.sh media-fault): memory-only media faults and the recovery counters.
        #[cfg(feature = "debug-probes")]
        "media_fault.set" => with_json(name, input, crate::media_fault::set),
        "hardware.profile_name" => with_json(name, input, |p: String| hardware::profile_name(&p)),
        "hardware.from_accepted_sizes" => with_json(name, input, |a: Sizes| {
            hardware::from_accepted_sizes(&a.sizes)
        }),
        "tracks.detail_owner_id" => with_json(name, input, |a: DetailOwnerArgs| {
            track_preferences::detail_owner_id(a.series_id.as_deref(), &a.content_id)
        }),
        "tracks.player_owner_id" => with_json(name, input, |a: PlayerOwnerArgs| {
            track_preferences::player_owner_id(
                a.item_type.as_deref(),
                a.series_id.as_deref(),
                &a.content_id,
            )
        }),
        "tracks.audio_choice" => with_json(name, input, |a: AudioChoiceArgs| {
            track_preferences::audio_choice(&a.version, a.ordinal)
        }),
        "tracks.subtitle_choice" => with_json(name, input, |a: SubtitleChoiceArgs| {
            track_preferences::subtitle_choice(&a.version, a.selection_index)
        }),
        "tracks.subtitle_off" => with_json(name, input, |_: serde_json::Value| {
            track_preferences::subtitle_off()
        }),
        "tracks.resolve_audio_ordinal" => with_json(name, input, |a: ResolveAudioArgs| {
            track_preferences::resolve_audio_ordinal(&a.choice, &a.tracks)
        }),
        "tracks.player_plays" => with_json(name, input, |a: PlayerPlaysArgs| {
            track_preferences::player_plays(&a.pick, &a.plan, a.requested_file_id.as_deref())
        }),
        "tracks.player_write_for" => with_json(name, input, |a: PlayerWriteArgs| {
            track_preferences::player_write_for(
                &a.detail,
                &a.plan,
                &a.pick,
                a.requested_file_id.as_deref(),
            )
        }),
        "tracks.player_settle" => with_json(name, input, |a: PlayerSettleArgs| {
            track_preferences::player_settle(
                a.audio.as_ref(),
                a.subtitle.as_ref(),
                &a.detail,
                &a.plan,
                a.requested_file_id.as_deref(),
            )
        }),
        "tracks.choice_return_with" => with_json(name, input, |a: ChoiceReturnWithArgs| {
            track_preferences::choice_return_with(a.pending.as_ref(), &a.owner_id, a.kind)
        }),
        "server_address.try_parse" => with_json(name, input, |a: OptStringArg| {
            saved_servers::try_parse_server_address(a.input.as_deref())
        }),
        "server_address.to_base_url" => {
            with_json(name, input, |a: UrlArg| saved_servers::to_base_url(&a.url))
        }
        "server_address.id_for" => {
            with_json(name, input, |a: UrlArg| saved_servers::id_for(&a.url))
        }
        "server_address.display_name" => with_json(name, input, |a: ServerDisplayNameArg| {
            saved_servers::server_display_name(
                &a.url,
                a.fetched_name.as_deref(),
                a.user_override_name.as_deref(),
            )
        }),
        "saved_servers.account_display_name" => with_json(name, input, |a: OptStringArg| {
            saved_servers::account_display_name(a.input.as_deref())
        }),
        "saved_servers.validate" => with_json(name, input, |a: ValidateStateArg| {
            Checked::from(saved_servers::validate(a.state))
        }),
        "saved_servers.migrate_parse_v1" => with_json(name, input, |a: V1JsonArg| {
            Checked::from(saved_servers::migrate_parse_v1(&a.v1_json))
        }),
        "saved_servers.migrate_from_legacy" => with_json(name, input, |a: MigrateLegacyArg| {
            saved_servers::migrate_from_legacy(&a.legacy, a.now_ms)
        }),
        "saved_servers.migrate_finish" => with_json(name, input, |a: MigrateFinishArg| {
            saved_servers::migrate_finish(a.v1, &a.signed_in, &a.new_account_ids)
        }),
        "saved_servers.sorted" => {
            with_json(name, input, |a: StateArg| saved_servers::sorted(&a.state))
        }
        "saved_servers.accounts_on" => with_json(name, input, |a: StateIdArg| {
            saved_servers::accounts_on(&a.state, &a.id)
        }),
        "saved_servers.groups" => {
            with_json(name, input, |a: StateArg| saved_servers::groups(&a.state))
        }
        "saved_servers.add_and_activate" => with_json(name, input, |a: AddAndActivateArg| {
            saved_servers::add_and_activate(
                a.state,
                &a.base_url,
                a.name,
                a.verified_server_id,
                a.now_ms,
            )
        }),
        "saved_servers.activate" => with_json(name, input, |a: ActivateArg| {
            Checked::from(saved_servers::activate(a.state, &a.id, a.now_ms))
        }),
        "saved_servers.activate_account" => with_json(name, input, |a: ActivateAccountArg| {
            Checked::from(saved_servers::activate_account(
                a.state,
                &a.server_id,
                a.account_id,
                a.now_ms,
            ))
        }),
        "saved_servers.update_active" => with_json(name, input, |a: UpdateActiveArg| {
            saved_servers::update_active(a.state, a.updated)
        }),
        "saved_servers.update_account" => with_json(name, input, |a: UpdateAccountArg| {
            saved_servers::update_account(a.state, &a.account_id, a.updated)
        }),
        "saved_servers.record_profile_count" => {
            with_json(name, input, |a: RecordProfileCountArg| {
                saved_servers::record_profile_count(a.state, &a.account_id, a.count)
            })
        }
        "saved_servers.adopt_sign_in" => with_json(name, input, |a: AdoptSignInArg| {
            Checked::from(saved_servers::adopt_sign_in(
                a.state,
                a.server_user_id,
                a.username,
                a.now_ms,
                a.new_account_id,
            ))
        }),
        "saved_servers.mark_needs_sign_in" => with_json(name, input, |a: StateIdArg| {
            saved_servers::mark_needs_sign_in(a.state, &a.id)
        }),
        "saved_servers.remove_account" => with_json(name, input, |a: RemoveAccountArg| {
            Checked::from(saved_servers::remove_account(
                a.state,
                &a.account_id,
                a.remove_server,
            ))
        }),
        "saved_servers.remove" => with_json(name, input, |a: StateIdArg| {
            saved_servers::remove_server(a.state, &a.id)
        }),
        "saved_servers.remove_accountless_servers" => with_json(name, input, |a: StateArg| {
            saved_servers::remove_accountless_servers(a.state)
        }),
        "saved_servers.route" => with_json(name, input, |a: RouteArg| {
            saved_servers::route(&a.state, a.selection_required, &a.session_account_ids)
        }),
        "saved_servers.requires_http_approval" => with_json(name, input, |a: HttpApprovalArg| {
            saved_servers::requires_http_approval(&a.state, a.origin_digest.as_deref())
        }),
        "saved_servers.approve_http" => with_json(name, input, |a: ApproveHttpArg| {
            saved_servers::approve_http(a.state, &a.origin_digest)
        }),
        "connection_settings.notice_for_test" => with_json(name, input, |a: NoticeForTestArg| {
            connection_settings::notice_for_test(
                a.media_active,
                a.has_outcome,
                a.retry_after_ticks,
                a.has_result,
                a.report_accepted,
                a.now_ticks,
            )
        }),
        "connection_settings.notice_text" => with_json(name, input, |a: NoticeTextArg| {
            connection_settings::notice_text(a.kind, a.retry_until_ticks, a.now_ticks)
        }),
        "connection_settings.build" => with_json(name, input, |a: ConnectionSettingsBuildArg| {
            connection_settings::build(
                a.mode_supported,
                &a.mode_value,
                a.connection.as_ref(),
                a.offered,
                a.metered,
                a.testing,
                a.notice.as_ref(),
                a.now_ticks,
            )
        }),
        "connection_settings.speed_line" => with_json(name, input, |a: SpeedLineArg| {
            connection_settings::speed_line(
                a.probe.as_ref(),
                a.playback_sample.as_ref(),
                a.now_ticks,
            )
        }),
        "connection_settings.learned_limit_label" => {
            with_json(name, input, |a: connection_settings::LearnedLimitInput| {
                connection_settings::learned_limit_label(&a)
            })
        }
        "connection_settings.age" => with_json(name, input, |a: AgeArg| {
            connection_settings::age(a.measured_at_ticks, a.now_ticks)
        }),
        "connection_settings.transport" => with_json(name, input, |a: OptStringArg| {
            connection_settings::transport(a.input.as_deref())
        }),
        "connection_settings.count" => with_json(name, input, |a: CountArg| {
            connection_settings::count(a.count, &a.one, &a.other)
        }),
        "card_overlay.from_responses" => {
            with_json(name, input, |arg: card_overlay::FromResponsesArgs| {
                card_overlay::from_responses(&arg)
            })
        }
        "card_overlay.resolve" => with_json(name, input, |arg: card_overlay::ResolveArgs| {
            card_overlay::resolve(&arg)
        }),
        "card_overlay.values_from_catalog" => {
            with_json(name, input, |arg: card_overlay::CatalogValuesArgs| {
                card_overlay::values_from_catalog(&arg)
            })
        }
        "home_sections.canonical_configs" => with_json(name, input, |a: Vec<Option<String>>| {
            home_sections::canonical_configs(&a)
        }),
        "home_sections.config_string" => {
            with_json(name, input, |a: home_sections::ConfigStringArgs| {
                home_sections::config_string(&a)
            })
        }
        "home_sections.single_config" => {
            with_json(name, input, |a: home_sections::SingleConfigArgs| {
                home_sections::single_config(&a)
            })
        }
        "home_sections.row_facts" => with_json(name, input, |a: Vec<home_sections::FactsArgs>| {
            home_sections::row_facts(&a)
        }),
        "home_sections.next_append_position" => with_json(name, input, |a: Vec<i64>| {
            home_sections::next_append_position(a.into_iter())
        }),
        "home_sections.edit" => with_json(name, input, |a: home_sections::editor::EditArgs| {
            home_sections::editor::edit(&a)
        }),
        "home_sections.add" => with_json(name, input, |a: home_sections::editor::AddArgs| {
            home_sections::editor::add(&a)
        }),
        "home_sections.overrides" => {
            with_json(name, input, |a: home_sections::overrides::OverridesArgs| {
                home_sections::overrides::overrides(&a)
            })
        }
        "subtitle_appearance.from_wire" => with_json(name, input, |a: AppearanceFieldsArg| {
            crate::subtitle_appearance::from_wire(a.fields.as_ref())
        }),
        "subtitle_appearance.sanitized" => {
            with_json(name, input, crate::subtitle_appearance::sanitized)
        }
        "subtitle_appearance.hex" => with_json(name, input, |a: OptStringArg| {
            crate::subtitle_appearance::hex(a.input.as_deref())
        }),
        "subtitle_appearance.valid_family" => with_json(name, input, |a: OptStringArg| {
            crate::subtitle_appearance::valid_family(a.input.as_deref())
        }),
        "subtitle_appearance.rgb" => with_json(name, input, |a: StringInputArg| {
            crate::subtitle_appearance::rgb(&a.input)
        }),
        "subtitle_appearance.supports_text_opacity" => with_json(name, input, |a: RevisionArg| {
            crate::subtitle_appearance::supports_text_opacity(a.revision)
        }),
        "catalog_sort.fields" => with_json(name, input, |_: serde::de::IgnoredAny| {
            catalog_browse::fields()
        }),
        "catalog_sort.for_library" => {
            with_json(name, input, |a: catalog_browse::ForLibraryArgs| {
                catalog_browse::for_library(a.library_type.as_deref(), a.media_scope.as_deref())
            })
        }
        "catalog_sort.from_wire" => with_json(name, input, |a: catalog_browse::FromWireArgs| {
            catalog_browse::from_wire(a.value.as_deref())
        }),
        "catalog_sort.applies_to" => {
            with_json(name, input, |a: catalog_browse::FieldRelevanceArgs| {
                catalog_browse::applies_to_call(&a)
            })
        }
        "catalog_sort.label_for" => {
            with_json(name, input, |a: catalog_browse::FieldRelevanceArgs| {
                catalog_browse::label_for_call(&a)
            })
        }
        "catalog_sort.direction_label" => {
            with_json(name, input, |a: catalog_browse::DirectionArgs| {
                catalog_browse::direction_label(a.style, a.descending)
            })
        }
        "catalog_sort.options" => with_json(name, input, |a: catalog_browse::OptionsArgs| {
            catalog_browse::options_call(&a)
        }),
        // Slice 24: profile form, access limits, avatar presets and device codes.
        "avatar_presets.styles" => with_json(name, input, |_: serde::de::IgnoredAny| {
            crate::avatar_presets::STYLES
        }),
        "avatar_presets.batch" => with_json(name, input, |a: crate::avatar_presets::BatchArgs| {
            crate::avatar_presets::batch(&a.style_id, a.batch)
        }),
        "avatar_presets.parse" => with_json(name, input, |a: OptStringArg| {
            crate::avatar_presets::parse(a.input.as_deref())
        }),
        "avatar_presets.effective_reference" => {
            with_json(name, input, |a: crate::avatar_presets::EffectiveArgs| {
                crate::avatar_presets::effective_reference(&a)
            })
        }
        "avatar_presets.preview_tint" => {
            with_json(name, input, |a: crate::avatar_presets::TintArgs| {
                crate::avatar_presets::preview_tint(&a.name, &a.avatar)
            })
        }
        "profile_access.ratings" => with_json(name, input, |_: serde::de::IgnoredAny| {
            crate::profile_form::RATINGS
        }),
        "profile_access.rating_options" => with_json(name, input, |a: OptStringArg| {
            crate::profile_form::rating_options(a.input.as_deref())
        }),
        "profile_access.rating_caption" => with_json(name, input, |a: OptStringArg| {
            crate::profile_form::rating_caption(a.input.as_deref())
        }),
        "profile_access.with_child" => with_json(name, input, crate::profile_form::with_child),
        "profile_access.allowlist_changed" => {
            with_json(name, input, |a: crate::profile_form::AllowlistArgs| {
                a.access.allowlist_changed_from(&a.loaded)
            })
        }
        "profile_access.needs_library" => {
            with_json(name, input, |a: crate::profile_form::NeedsLibraryArgs| {
                a.access
                    .needs_library(a.loaded.as_ref(), a.assignable.as_deref())
            })
        }
        "profile_form.validate" => {
            with_json(name, input, |a: crate::profile_form::ValidateArgs| {
                crate::profile_form::validate(&a)
            })
        }
        "profile_form.pin_change" => with_json(name, input, crate::profile_form::pin_change),
        "profile_form.update" => with_json(name, input, |a: crate::profile_form::UpdateArgs| {
            crate::profile_form::update(&a)
        }),
        "device_code.normalize" => with_json(name, input, |a: StringInputArg| {
            crate::device_code::normalize(&a.input)
        }),
        "device_code.display" => with_json(name, input, |a: StringInputArg| {
            crate::device_code::display(&a.input)
        }),
        "device_code.activate_text" => {
            with_json(name, input, |a: crate::device_code::ActivateArgs| {
                crate::device_code::activate_text(a.uri.as_deref(), &a.complete)
            })
        }
        "requests.progress" => with_json(name, input, |a: RequestProgressArgs| {
            request_presentation::progress(
                a.state.as_deref(),
                a.status.as_deref(),
                a.outcome.as_deref(),
                a.reason.as_deref(),
            )
        }),
        "requests.record_progress" => with_json(name, input, |a: RequestRecordArgs| {
            request_presentation::record_progress(&a.record)
        }),
        "requests.title_progress" => with_json(name, input, |a: RequestTitleArgs| {
            request_presentation::title_progress(a.availability.as_deref(), a.request.as_ref())
        }),
        "requests.detail_title" => with_json(name, input, |a: RequestDetailTitleArgs| {
            let label = a.long_label.unwrap_or_default().into();
            request_presentation::detail_title(a.display, &label, a.reason.as_deref())
        }),
        "requests.is_removable_failure" => with_json(name, input, |a: RequestRecordArgs| {
            request_presentation::is_removable_failure(&a.record)
        }),
        "requests.supports" => with_json(name, input, |a: OptStringArg| {
            request_presentation::supports(a.input.as_deref())
        }),
        "requests.can_request" => with_json(name, input, |a: OptStringArg| {
            request_presentation::can_request(a.input.as_deref())
        }),
        "requests.media_type_label" => with_json(name, input, |a: OptStringArg| {
            request_presentation::media_type_label(a.input.as_deref().unwrap_or_default())
        }),
        "requests.reason_copy" => with_json(name, input, |a: OptStringArg| {
            request_presentation::reason_copy(a.input.as_deref())
        }),
        "requests.quality_summary" => with_json(name, input, |a: RequestTargetsArgs| {
            request_presentation::quality_summary(&a.targets)
        }),
        "requests.rows" => with_json(name, input, |a: crate::request_rows::RowsArgs| {
            crate::request_rows::rows(&a)
        }),
        "requests.recommendations" => with_json(name, input, |a: RequestResultsArgs| {
            crate::request_rows::recommendations(&a.results)
        }),
        "requests.detail" => with_json(name, input, |a: crate::request_detail::DetailArgs| {
            crate::request_detail::snapshot(&a)
        }),
        "problem_log.describe" => with_json(name, input, |a: crate::problem_log::ProblemFacts| {
            crate::problem_log::describe(&a)
        }),
        "device_naming.first_fitted" => with_json(name, input, |a: DeviceNamesArg| {
            crate::device_naming::first_fitted(&a.names)
        }),
        // Slice 25: the playback stats and the Options panel's Info facts.
        "playback_stats.plan_facts" => with_json(
            name,
            input,
            |a: crate::playback_stats::plan_facts::PlanFactsArgs| {
                crate::playback_stats::plan_facts::plan_facts(&a)
            },
        ),
        "playback_stats.sections" => {
            with_json(name, input, |a: crate::playback_stats::rows::StatsArgs| {
                crate::playback_stats::rows::official_sections(&a)
            })
        }
        "playback_stats.shelf_pages" => {
            with_json(name, input, |a: crate::playback_stats::rows::ShelfArgs| {
                crate::playback_stats::rows::shelf_pages(&a)
            })
        }
        "playback_stats.hud_rows" => {
            with_json(name, input, |a: crate::playback_stats::rows::StatsArgs| {
                crate::playback_stats::rows::hud_rows(&a)
            })
        }
        "playback_stats.options_facts" => with_json(
            name,
            input,
            |a: crate::playback_stats::options_facts::OptionsFactsArgs| {
                crate::playback_stats::options_facts::options_facts(&a)
            },
        ),
        "playback_stats.label" => with_json(
            name,
            input,
            |a: crate::playback_stats::labels::LabelArgs| crate::playback_stats::labels::label(&a),
        ),
        "playback_stats.metadata_ids" => with_json(name, input, |a: Vec<Option<String>>| {
            crate::playback_stats::metadata_ids(&a)
        }),
        _ => Err(format!("unknown function {name}")),
    }
}

#[derive(serde::Deserialize)]
struct RequestProgressArgs {
    state: Option<String>,
    status: Option<String>,
    outcome: Option<String>,
    reason: Option<String>,
}

#[derive(serde::Deserialize)]
struct RequestRecordArgs {
    record: request_presentation::Record,
}

#[derive(serde::Deserialize)]
struct RequestTitleArgs {
    availability: Option<String>,
    request: Option<request_presentation::MediaState>,
}

#[derive(serde::Deserialize)]
struct RequestDetailTitleArgs {
    display: request_presentation::Display,
    long_label: Option<String>,
    reason: Option<String>,
}

#[derive(serde::Deserialize)]
struct RequestTargetsArgs {
    targets: Vec<request_presentation::Target>,
}

#[derive(serde::Deserialize)]
struct RequestResultsArgs {
    results: Vec<request_presentation::MediaResult>,
}

#[derive(serde::Deserialize)]
struct DetailOwnerArgs {
    series_id: Option<String>,
    content_id: String,
}

#[derive(serde::Deserialize)]
struct PlayerOwnerArgs {
    item_type: Option<String>,
    series_id: Option<String>,
    content_id: String,
}

#[derive(serde::Deserialize)]
struct AudioChoiceArgs {
    version: crate::models::FileVersion,
    ordinal: i32,
}

#[derive(serde::Deserialize)]
struct SubtitleChoiceArgs {
    version: crate::models::FileVersion,
    selection_index: i32,
}

#[derive(serde::Deserialize)]
struct ResolveAudioArgs {
    choice: crate::models::AudioPreferenceUpdate,
    tracks: Vec<crate::models::AudioTrack>,
}

#[derive(serde::Deserialize)]
struct PlayerPlaysArgs {
    pick: crate::track_preferences::PlayerTrackPick,
    plan: crate::models::PlaybackPlan,
    requested_file_id: Option<String>,
}

#[derive(serde::Deserialize)]
struct PlayerWriteArgs {
    detail: crate::track_preferences::ItemDetailInput,
    plan: crate::models::PlaybackPlan,
    pick: crate::track_preferences::PlayerTrackPick,
    requested_file_id: Option<String>,
}

#[derive(serde::Deserialize)]
struct PlayerSettleArgs {
    audio: Option<crate::track_preferences::PlayerTrackPick>,
    subtitle: Option<crate::track_preferences::PlayerTrackPick>,
    detail: crate::track_preferences::ItemDetailInput,
    plan: crate::models::PlaybackPlan,
    requested_file_id: Option<String>,
}

#[derive(serde::Deserialize)]
struct ChoiceReturnWithArgs {
    pending: Option<crate::track_preferences::PlayerTrackChoiceReturn>,
    owner_id: String,
    kind: crate::track_preferences::PlayerTrackKind,
}

#[derive(serde::Deserialize)]
struct DeviceNamesArg {
    names: Vec<Option<String>>,
}

#[derive(serde::Deserialize)]
struct AppearanceFieldsArg {
    fields: Option<serde_json::Map<String, serde_json::Value>>,
}

#[derive(serde::Deserialize)]
struct StringInputArg {
    input: String,
}

#[derive(serde::Deserialize)]
struct RevisionArg {
    revision: Option<i64>,
}

#[derive(serde::Deserialize)]
struct OptStringArg {
    input: Option<String>,
}

#[derive(serde::Deserialize)]
struct UrlArg {
    url: String,
}

#[derive(serde::Deserialize)]
struct ServerDisplayNameArg {
    url: String,
    fetched_name: Option<String>,
    user_override_name: Option<String>,
}

#[derive(serde::Deserialize)]
struct ValidateStateArg {
    state: Option<crate::saved_servers::RawSavedServerState>,
}

#[derive(serde::Deserialize)]
struct V1JsonArg {
    v1_json: String,
}

#[derive(serde::Deserialize)]
struct MigrateLegacyArg {
    legacy: crate::saved_servers::LegacyServerSession,
    now_ms: i64,
}

#[derive(serde::Deserialize)]
struct MigrateFinishArg {
    v1: crate::saved_servers::V1State,
    signed_in: Vec<bool>,
    new_account_ids: Vec<String>,
}

#[derive(serde::Deserialize)]
struct StateArg {
    state: crate::saved_servers::SavedServerState,
}

#[derive(serde::Deserialize)]
struct StateIdArg {
    state: crate::saved_servers::SavedServerState,
    id: String,
}

#[derive(serde::Deserialize)]
struct AddAndActivateArg {
    state: crate::saved_servers::SavedServerState,
    base_url: String,
    name: Option<String>,
    verified_server_id: Option<String>,
    now_ms: i64,
}

#[derive(serde::Deserialize)]
struct ActivateArg {
    state: crate::saved_servers::SavedServerState,
    id: String,
    now_ms: i64,
}

#[derive(serde::Deserialize)]
struct ActivateAccountArg {
    state: crate::saved_servers::SavedServerState,
    server_id: String,
    account_id: Option<String>,
    now_ms: i64,
}

#[derive(serde::Deserialize)]
struct UpdateActiveArg {
    state: crate::saved_servers::SavedServerState,
    updated: crate::saved_servers::SavedServer,
}

#[derive(serde::Deserialize)]
struct UpdateAccountArg {
    state: crate::saved_servers::SavedServerState,
    account_id: String,
    updated: crate::saved_servers::SavedAccount,
}

#[derive(serde::Deserialize)]
struct RecordProfileCountArg {
    state: crate::saved_servers::SavedServerState,
    account_id: String,
    count: i32,
}

#[derive(serde::Deserialize)]
struct AdoptSignInArg {
    state: crate::saved_servers::SavedServerState,
    server_user_id: Option<String>,
    username: Option<String>,
    now_ms: i64,
    new_account_id: String,
}

#[derive(serde::Deserialize)]
struct RemoveAccountArg {
    state: crate::saved_servers::SavedServerState,
    account_id: String,
    remove_server: bool,
}

#[derive(serde::Deserialize)]
struct RouteArg {
    state: crate::saved_servers::SavedServerState,
    selection_required: bool,
    session_account_ids: Vec<String>,
}

#[derive(serde::Deserialize)]
struct HttpApprovalArg {
    state: crate::saved_servers::SavedServerState,
    origin_digest: Option<String>,
}

#[derive(serde::Deserialize)]
struct ApproveHttpArg {
    state: crate::saved_servers::SavedServerState,
    origin_digest: String,
}

#[derive(serde::Deserialize)]
struct NoticeForTestArg {
    media_active: bool,
    has_outcome: bool,
    retry_after_ticks: Option<i64>,
    has_result: bool,
    report_accepted: bool,
    now_ticks: i64,
}

#[derive(serde::Deserialize)]
struct NoticeTextArg {
    kind: crate::connection_settings::ConnectionSpeedNoticeKind,
    retry_until_ticks: Option<i64>,
    now_ticks: i64,
}

#[derive(serde::Deserialize)]
struct ConnectionSettingsBuildArg {
    mode_supported: bool,
    mode_value: String,
    connection: Option<crate::connection_settings::ConnectionStateInput>,
    offered: bool,
    metered: bool,
    testing: bool,
    notice: Option<crate::connection_settings::ConnectionSpeedNoticeDto>,
    now_ticks: i64,
}

#[derive(serde::Deserialize)]
struct SpeedLineArg {
    probe: Option<crate::connection_settings::ProbeInput>,
    playback_sample: Option<crate::connection_settings::PlaybackSampleInput>,
    now_ticks: i64,
}

#[derive(serde::Deserialize)]
struct AgeArg {
    measured_at_ticks: Option<i64>,
    now_ticks: i64,
}

#[derive(serde::Deserialize)]
struct CountArg {
    count: i32,
    one: String,
    other: String,
}

fn with_json<I: DeserializeOwned, O: Serialize>(
    name: &str,
    input: &[u8],
    function: impl FnOnce(I) -> O,
) -> Result<Vec<u8>, String> {
    // serde_json's messages quote unexpected input, so report only where the JSON went wrong.
    let argument = serde_json::from_slice(input).map_err(|error| {
        format!(
            "{name}: argument is not valid JSON for this function (line {}, column {})",
            error.line(),
            error.column()
        )
    })?;
    serde_json::to_vec(&function(argument))
        .map_err(|_| format!("{name}: result could not be serialised"))
}

pub(crate) fn error_body(message: &str) -> Vec<u8> {
    serde_json::to_vec(message).unwrap_or_else(|_| b"\"error\"".to_vec())
}

/// # Safety
///
/// `pointer` must point to `len` readable bytes unless `len` is 0.
pub(crate) unsafe fn bytes<'a>(pointer: *const u8, len: usize) -> Option<&'a [u8]> {
    if len == 0 {
        Some(&[])
    } else if pointer.is_null() {
        None
    } else {
        // SAFETY: non-null, and the caller guarantees `len` readable bytes.
        Some(unsafe { std::slice::from_raw_parts(pointer, len) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip(name: &str, input: &str) -> (i32, String) {
        let mut output = std::ptr::null_mut();
        let mut output_len = 0;
        // SAFETY: valid slices and out-pointers; the buffer is released below.
        let status = unsafe {
            bale_core_call(
                name.as_ptr(),
                name.len(),
                input.as_ptr(),
                input.len(),
                &mut output,
                &mut output_len,
            )
        };
        // SAFETY: the buffer and length come straight from bale_core_call.
        let text = unsafe {
            String::from_utf8(std::slice::from_raw_parts(output, output_len).to_vec()).unwrap()
        };
        // SAFETY: released once, exactly as returned.
        unsafe { bale_core_free(output, output_len) };
        (status, text)
    }

    #[test]
    fn calls_return_json() {
        assert_eq!(
            round_trip("software_decode.normalize_codec", "\" H.265 \""),
            (CALL_OK, "\"hevc\"".into())
        );
        assert_eq!(
            round_trip("software_decode.normalize_codec", "null"),
            (CALL_OK, "null".into())
        );
    }

    #[test]
    fn failures_return_a_message_without_the_argument() {
        let (status, text) = round_trip("software_decode.normalize_codec", "{\"secret\": 1}");
        assert_eq!(status, CALL_FAILED);
        assert!(!text.contains("secret"), "{text}");
        assert_eq!(round_trip("nope", "null").0, CALL_FAILED);
    }

    #[test]
    fn rejects_null_and_non_utf8_arguments() {
        let mut output = std::ptr::null_mut();
        let mut output_len = 0;
        // SAFETY: deliberately invalid arguments the function must reject without reading.
        unsafe {
            assert_eq!(
                bale_core_call(
                    std::ptr::null(),
                    3,
                    b"null".as_ptr(),
                    4,
                    &mut output,
                    &mut output_len
                ),
                CALL_INVALID_ARGUMENT
            );
            assert_eq!(
                bale_core_call(
                    b"\xff".as_ptr(),
                    1,
                    b"null".as_ptr(),
                    4,
                    &mut output,
                    &mut output_len
                ),
                CALL_INVALID_ARGUMENT
            );
            assert_eq!(
                bale_core_call(
                    b"x".as_ptr(),
                    1,
                    b"null".as_ptr(),
                    4,
                    std::ptr::null_mut(),
                    &mut output_len
                ),
                CALL_INVALID_ARGUMENT
            );
            bale_core_free(std::ptr::null_mut(), 0);
        }
        assert!(output.is_null());
    }
}
