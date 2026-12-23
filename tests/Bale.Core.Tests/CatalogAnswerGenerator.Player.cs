using System.Text.Json.Nodes;

namespace Bale.Core.Tests;

// The answers to the player's calls (silo-server protocol_v3.go).
internal sealed partial class CatalogAnswerGenerator
{
    private static readonly string[] VideoCodecs = ["hevc", "h264", "av1", "vp9", "HEVC", " h265 ", "vc1", "mpeg4", "", "x"];
    private static readonly string[] AudioCodecs = ["aac", "eac3", "ac3", "truehd", "dts", "MLP FBA", "pcm_s24le", "", "x"];
    private static readonly string[] Ranges = ["sdr", "hdr10", "hlg", "dv", "HDR10", " sdr ", "hdr10_plus", "", "x"];
    private static readonly string[] Containers = ["mkv", "mp4", " MKV ", "webm", "avi", "ts", "", "x"];
    private static readonly string[] Files = ["a", "b", "7", " a ", ""];
    private static readonly double[] Seconds = [0, -0.0, 0.04, 12.5, 118, 120.123, 5400.5, 10_800, -3, 1e9, 1e300, 5e-324];

    /// <summary>Whether an answer has every field there is, each of its own type.</summary>
    private bool _whole;

    private void Put(JsonObject target, string name, Func<JsonNode?> value)
    {
        if (_whole) target[name] = value();
        else Set(target, name, 85, value);
    }

    private void PutTexts(JsonObject target, Func<string> text, params string[] names)
    {
        foreach (var name in names) Put(target, name, () => text());
    }

    private void PutFlags(JsonObject target, params string[] names)
    {
        foreach (var name in names) Put(target, name, () => Chance(50));
    }

    private void PutNumbers(JsonObject target, params string[] names)
    {
        foreach (var name in names) Put(target, name, () => Pick(Integers));
    }

    private void PutSeconds(JsonObject target, params string[] names)
    {
        foreach (var name in names) Put(target, name, () => Pick(Seconds));
    }

    /// <summary>An object. One that isn't whole may be something else, which the generated client takes for one without fields.</summary>
    private void PutObject(JsonObject target, string name, Action<JsonObject> fill) => Put(target, name, () =>
    {
        if (!_whole && Chance(5)) return Pick<JsonNode>(7, "text", new JsonArray(1));
        var value = new JsonObject { ["unknown_field"] = new JsonObject { ["deep"] = new JsonArray(1, "x", null) } };
        fill(value);
        return value;
    });

    private void PutList(JsonObject target, string name, Action<JsonObject> fill) => Put(target, name, () =>
    {
        var list = new JsonArray();
        for (var count = rng.Next(_whole ? 1 : 0, 4); count > 0; count--)
        {
            var entry = new JsonObject { ["unknown_field"] = 1 };
            fill(entry);
            list.Add(!_whole && Chance(5) ? Pick<JsonNode>(7, "text", new JsonArray()) : entry);
        }
        return list;
    });

    private void PutTextList(JsonObject target, string name, params string[] texts) => Put(target, name, () =>
    {
        var list = new JsonArray(Pick(texts));
        for (var count = rng.Next(3); count > 0; count--) list.Add(!_whole && Chance(10) ? Pick<JsonNode>(7, new JsonObject()) : Pick(texts));
        return list;
    });

    /// <summary>One of a fixed set, which the generated client fails on when it is no text (<see cref="SetName"/>).</summary>
    private void PutName(JsonObject target, string name, params string[] names)
    {
        if (_whole) target[name] = Pick(names);
        else SetName(target, name, [.. names, "other", "", null]);
    }

    /// <summary>The answer to a start or a replan.</summary>
    /// <param name="whole">With every field of the contract, each of its own type.</param>
    public string Decision(bool whole = false)
    {
        _whole = whole;
        var decision = new JsonObject { ["unknown_field"] = new JsonArray(1, "x", null, new JsonObject()) };
        PutNumbers(decision, "protocol_version");
        PutTexts(decision, () => Pick("playable", "playable", "terminal", "adaptation_unavailable", ""), "outcome");
        PutTexts(decision, () => Pick("session", "s/1 é", ""), "session_id");
        PutTextList(decision, "server_features", "playback_plan_v3", "neutral_playback_v3_contract_v1", "seek_reanchor_v1", "plan_active_quality_v1", "x");
        PutObject(decision, "terminal", terminal =>
        {
            PutTexts(terminal, () => Pick("no_compatible_route", "bandwidth_too_low", ""), "reason");
            PutTexts(terminal, Text, "message");
            PutFlags(terminal, "retryable");
        });
        PutObject(decision, "playback_plan", Plan);
        return decision.ToJsonString();
    }

    private void Plan(JsonObject plan)
    {
        PutNumbers(plan, "protocol_version");
        PutTexts(plan, Text, "active_quality", "expires_at");
        PutTexts(plan, () => Pick("plan-1", "plan-2"), "plan_id", "plan_attempt_key");
        PutTexts(plan, () => Pick("session", "s2"), "session_id");
        PutTexts(plan, () => Pick(Files), "requested_media_file_id", "effective_media_file_id");
        PutTexts(plan, () => Pick("original_http", "original_http", "server_remux_progressive", "server_remux_hls", "server_transcode_hls", "HLS", ""), "delivery");
        PutTexts(plan, () => Pick("direct_play", "client_dv8_base_layer", "client_dv7_to_hdr10", "client_managed_dynamic_range", "bitrate_limit", ""), "decision_reason");
        PutTexts(plan, () => Pick("preserve", "allow_loss", ""), "subtitle_fidelity_policy");
        PutName(plan, "media_transport", "regular", "direct");
        PutObject(plan, "bandwidth_limit", limit =>
        {
            limit["expires_at"] = "2026-12-23T12:10:00Z";
            PutNumbers(limit, "kbps");
            PutName(limit, "source", "observed_rebuffer");
        });
        PutObject(plan, "stream", stream =>
        {
            PutTexts(stream, Url, "url", "header_refresh_url", "parallel_range_url");
            PutTexts(stream, () => Pick("http", "hls", "HLS", "http_progressive"), "protocol");
            PutTexts(stream, () => Pick(Containers), "container");
            PutTexts(stream, () => Pick("video/mp4", "video/x-matroska", "application/vnd.apple.mpegurl", ""), "mime_type");
            PutTexts(stream, () => Pick("none", "session"), "header_refresh");
            PutObject(stream, "headers", headers =>
            {
                headers.Remove("unknown_field");
                headers["X-Stream-Grant"] = Text();
                if (Chance(50)) headers["x-other"] = "é \"1\"";
                if (!_whole && Chance(20)) headers["x-number"] = 7;
            });
        });
        PutObject(plan, "timeline", timeline =>
        {
            PutSeconds(timeline, "source_start_seconds", "stream_origin_seconds", "player_start_seconds", "timeline_offset_seconds",
                "seek_window_start_seconds", "seek_window_end_seconds");
            PutFlags(timeline, "can_seek_anywhere");
            PutTexts(timeline, () => Pick("player_position", "source_position"), "seek_restoration");
        });
        PutObject(plan, "source", source =>
        {
            Media(source);
            PutTexts(source, () => Pick(Files), "media_file_id");
            PutTexts(source, () => Pick(Containers), "container");
            PutTexts(source, () => Pick("main 10", "high 10", "profile 1", "main", ""), "video_profile");
            PutTexts(source, () => Pick("tv", "pc", ""), "color_range");
            PutTexts(source, () => Pick("fel", "mel", ""), "dv_enhancement_layer");
            PutSeconds(source, "duration_seconds");
            Put(source, "bit_depth", () => Pick(8, 10, 12, 0));
            Put(source, "dolby_vision_profile", () => Pick(0, 5, 7, 8));
            Put(source, "dv_bl_compat_id", () => Pick(0, 1, 2, 4, 6));
            PutNumbers(source, "video_level", "dolby_vision_level");
            PutFlags(source, "hdr10_plus", "dv_base_layer_proven", "video_copy_unsafe");
        });
        PutObject(plan, "effective_recipe", recipe =>
        {
            Media(recipe);
            PutTexts(recipe, () => Pick("fmp4", "ts", ""), "segment_container");
            PutTexts(recipe, () => Pick("hvc1", "hev1", "avc1", ""), "video_sample_entry");
        });
        PutObject(plan, "selected_tracks", tracks =>
        {
            foreach (var name in new[] { "audio", "subtitle" })
            {
                PutObject(tracks, name, track =>
                {
                    PutTexts(track, () => Pick("file:a:audio:0", "file:a:subtitle:1", ""), "id");
                    Put(track, "index", () => Pick(-1, 0, 1, 2));
                });
            }
        });
        PutObject(plan, "subtitle", Subtitle);
        PutObject(plan, "claims", claims =>
        {
            PutObject(claims, "video", video =>
            {
                PutFlags(video, "hdr10", "hdr10_plus", "hlg", "dolby_vision");
                PutTexts(video, Text, "dolby_vision_reason");
            });
            PutObject(claims, "audio", audio =>
            {
                PutTexts(audio, () => Pick(AudioCodecs), "codec");
                PutFlags(audio, "passthrough", "atmos_preserved");
                PutTexts(audio, Text, "dts_variant", "reason");
            });
            PutObject(claims, "subtitles", subtitles =>
            {
                PutFlags(subtitles, "bitmap_overlay", "bitmap_sidecar", "ass_styling_preserved");
                PutTexts(subtitles, Text, "reason");
            });
        });
        PutList(plan, "transformations", transformation =>
        {
            PutTexts(transformation, () => Pick("client_dv7_to_hdr10", "client_dv7_to_hdr10", "server_remux", ""), "name");
            PutTexts(transformation, () => Pick("client", "client", "server"), "executor");
            PutTexts(transformation, () => Pick("1", "1", "2"), "recipe_version");
            Put(transformation, "validated_claims", () => Chance(60)
                ? new JsonArray("dolby_vision_metadata_removed", "hdr10_base_layer_preserved", "enhancement_layer_discarded")
                : TextArray("dolby_vision_metadata_removed", "x"));
        });
        PutList(plan, "applied_quirks", quirk => PutTexts(quirk, Text, "id", "action", "reason", "registry_revision"));
        PutTextList(plan, "runtime_corrections", "a", "b", "c");
        PutList(plan, "degradation_warnings", warning =>
        {
            PutTexts(warning, () => Pick("bandwidth_cap_applied", "quality_reduction_unavailable", ""), "code");
            PutTexts(warning, Text, "message");
        });
        PutList(plan, "available_qualities", quality =>
        {
            PutTexts(quality, () => Pick("original", "1080p-high", ""), "label");
            PutTexts(quality, Text, "display_name");
            PutNumbers(quality, "bitrate_kbps", "height");
            PutFlags(quality, "preserves_source");
        });
    }

    /// <summary>What a file and a recipe both say.</summary>
    private void Media(JsonObject media)
    {
        PutTexts(media, () => Pick(VideoCodecs), "video_codec");
        PutTexts(media, () => Pick(AudioCodecs), "audio_codec");
        PutTexts(media, () => Pick(Ranges), "dynamic_range");
        PutTexts(media, () => Pick("5.1", "7.1", "stereo", ""), "audio_layout");
        Put(media, "frame_rate", () => Pick(23.976, 24, 25, 29.97, 59.94, 60, 0, -1));
        Put(media, "width", () => Pick(720, 1920, 3840, 7680, 0));
        Put(media, "height", () => Pick(480, 1080, 2160, 4320, 0));
        PutNumbers(media, "bitrate_kbps", "audio_channels");
    }

    private void Subtitle(JsonObject subtitle)
    {
        PutTexts(subtitle, () => Pick("render", "render", "convert", "off", "burn_in", ""), "mode");
        PutTexts(subtitle, () => Pick("t1", "t2", ""), "track_id");
        // Subtitles of the container itself come without a file beside it.
        if (_whole || Chance(50))
        {
            PutObject(subtitle, "artifact", artifact =>
            {
                PutTexts(artifact, Url, "url");
                PutTexts(artifact, () => Pick("text/vtt", "text/x-ssa", ""), "mime_type");
                PutTexts(artifact, () => Pick("vtt", "ass", "sup", ""), "format");
                PutSeconds(artifact, "timing_origin_seconds");
            });
        }
        PutObject(subtitle, "embedded", embedded =>
        {
            Put(embedded, "stream_index", () => Pick(0, 3, 65_535, 65_536, -1));
            PutTexts(embedded, Text, "container_track_id");
        });
        PutObject(subtitle, "hls_rendition", rendition =>
        {
            PutTexts(rendition, () => Pick("subs", "English", ""), "group_id", "name");
            PutTexts(rendition, () => Pick("vtt", ""), "format");
            PutTexts(rendition, () => Pick("text/vtt", ""), "mime_type");
            PutNumbers(rendition, "index");
        });
        PutList(subtitle, "inventory", track =>
        {
            PutTexts(track, () => Pick("t1", "t2", ""), "track_id");
            PutTexts(track, () => Pick("embedded", "external", "downloaded"), "source");
            PutTexts(track, () => Pick("hdmv_pgs_subtitle", "dvd_subtitle", "dvb_subtitle", "subrip", "ass", ""), "codec");
            PutTexts(track, () => Pick("sidecar", "native", ""), "delivery");
            PutTexts(track, Text, "language", "label", "container_track_id", "sync_key");
            PutTexts(track, Url, "url", "font_bundle_url");
            Put(track, "stream_index", () => Pick(0, 3, 65_535, -1));
            PutNumbers(track, "combined_index", "stored_subtitle_id");
            PutFlags(track, "forced", "default", "hearing_impaired", "native_selectable", "unplayable");
            PutObject(track, "hls_rendition", rendition =>
            {
                PutTexts(rendition, Text, "group_id", "name");
                PutNumbers(rendition, "index");
            });
        });
    }

    /// <summary>What the server offers the player.</summary>
    public string Capabilities()
    {
        _whole = false;
        var answer = new JsonObject { ["unknown_field"] = 1 };
        PutFlags(answer, "allowed", "bandwidth_probe_automatic");
        PutName(answer, "state", "available", " AVAILABLE ", "disabled", "not_configured", "Not_Configured", "unsupported");
        Put(answer, "protocol_versions", () => new JsonArray(Enumerable.Range(0, rng.Next(4)).Select(_ => (JsonNode?)Pick(2, 3, 4)).ToArray()));
        PutTextList(answer, "features", "sequenced_progress_v1", "connection_speed_v1", "buffering_quality_v1", "x");
        PutTextList(answer, "deliveries", "original_http", "hls");
        PutTexts(answer, () => Pick("installation", "installation", "other", ""), "installation_id");
        PutTexts(answer, Text, "revision");
        PutTexts(answer, Url, "bandwidth_probe_url");
        PutNumbers(answer, "bandwidth_probe_target_kbps", "bandwidth_probe_max_age_seconds");
        return answer.ToJsonString();
    }

    /// <summary>Where a file has its intro, recap, credits and preview.</summary>
    public string Markers()
    {
        _whole = false;
        string[] kinds = ["intro", "credits", "recap", "preview"];
        var answer = new JsonObject { ["unknown_field"] = 1 };
        void Fill(JsonObject marker)
        {
            Put(marker, "start_seconds", () => Chance(80) ? Pick(0, 12.5, 30, 1200) : Pick(Seconds));
            Put(marker, "end_seconds", () => Chance(80) ? Pick(29.5, 90, 1290, 5400.5) : Pick(Seconds));
            PutTexts(marker, Url, "thumbnail_url");
        }
        PutTexts(answer, Text, "file_id");
        foreach (var kind in kinds) PutObject(answer, kind, Fill);
        PutList(answer, "marker_segments", segment =>
        {
            PutName(segment, "kind", kinds);
            Fill(segment);
        });
        return answer.ToJsonString();
    }

    /// <summary>The receipt for a progress report or a stop.</summary>
    public string Receipt()
    {
        _whole = false;
        var answer = new JsonObject { ["unknown_field"] = 1 };
        PutTexts(answer, () => Pick("applied", "replayed", "stale_sample", "stopped", ""), "outcome");
        PutTexts(answer, Text, "stop_id", "history_id");
        PutObject(answer, "accepted", accepted =>
        {
            PutNumbers(accepted, "sequence");
            PutSeconds(accepted, "position");
            PutFlags(accepted, "is_paused");
        });
        return answer.ToJsonString();
    }
}
