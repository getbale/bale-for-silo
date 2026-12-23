using System.Text.Json;
using Bale.Core.Api.Models;
using Bale.Core.Playback;
using PlaybackPlan = Bale.Core.Playback.PlaybackPlan;

namespace Bale.Core.Native;

/// <summary>What a plan says about its playback; the frame rate is C#'s (<see cref="PlaybackStats.ResolveFrameRate"/>).</summary>
internal sealed record PlaybackPlanFactsDto(bool Hls, string? BackendRoute, string? PlayMethod, string? Container, string? Delivery,
    string[] Notes, string HdrMode, string? Decision, string? Source, long? MediaBitrateBps, string? VersionSwap);

internal readonly record struct PlaybackStatsRowDto(string Label, string Value);

internal sealed record PlaybackStatsSectionDto(string Id, string Title, PlaybackStatsRowDto[] Rows);

/// <summary>
/// The playback stats, the Options panel's Info facts and the plan id check in native/bale-core (src/playback_stats/;
/// docs/rust-port.md slice 25). Only the plan fields these rules read cross: never its stream URL, headers or grants.
/// </summary>
internal static class BaleCorePlaybackStats
{
    public static PlaybackPlanFactsDto PlanFacts(PlaybackPlan plan, bool? isHls, IReadOnlyList<FileVersion>? versions) =>
        BaleCoreNative.Call("playback_stats.plan_facts", writer =>
        {
            WritePlan(writer, plan);
            if (isHls is { } hls) writer.WriteBoolean("is_hls", hls);
            else writer.WriteNull("is_hls");
            WriteSwapVersions(writer, plan, versions);
        }, BaleCoreJson.Default.PlaybackPlanFactsDto);

    public static PlaybackStatsSection[] Sections(PlaybackStats stats)
    {
        var text = new LoneSurrogates();
        var sections = BaleCoreNative.Call("playback_stats.sections", writer => WriteStats(writer, stats, text),
            BaleCoreJson.Default.PlaybackStatsSectionDtoArray);
        return Array.ConvertAll(sections, section => new PlaybackStatsSection(section.Id, section.Title, Rows(section.Rows, text)));
    }

    public static (string Label, string Value)[][] ShelfPages(PlaybackStats stats, PlaybackStatsDisplay? display)
    {
        var text = new LoneSurrogates();
        var pages = BaleCoreNative.Call("playback_stats.shelf_pages", writer =>
        {
            writer.WriteStartObject("stats");
            WriteStats(writer, stats, text);
            writer.WriteEndObject();
            WriteDisplay(writer, display, text);
        }, BaleCoreJson.Default.PlaybackStatsRowDtoArrayArray);
        return Array.ConvertAll(pages, page => Rows(page, text));
    }

    public static (string Label, string Value)[] HudRows(PlaybackStats stats)
    {
        var text = new LoneSurrogates();
        return Rows(BaleCoreNative.Call("playback_stats.hud_rows", writer => WriteStats(writer, stats, text),
            BaleCoreJson.Default.PlaybackStatsRowDtoArray), text);
    }

    public static string OptionsFacts(PlaybackPlan plan, string? clock, string? subtitles, AudioTrack? playingAudio)
    {
        var text = new LoneSurrogates();
        return text.Restore(BaleCoreNative.Call("playback_stats.options_facts", writer =>
        {
            WritePlan(writer, plan, text);
            writer.Text("clock", clock);
            writer.Text("subtitles", text.Replace(subtitles));
            if (playingAudio is null)
            {
                writer.WriteNull("playing_audio");
                return;
            }
            writer.WriteStartObject("playing_audio");
            writer.Text("codec", text.Replace(playingAudio.Codec));
            writer.Number("channels", playingAudio.Channels);
            writer.WriteEndObject();
        }, BaleCoreJson.Default.String))!;
    }

    /// <summary>One label by its Rust <c>LabelKind</c>, which reads the one value it needs.</summary>
    public static string? Label(string kind, string? value = null, long? count = null, double? number = null)
    {
        var text = new LoneSurrogates();
        return text.Restore(BaleCoreNative.Call("playback_stats.label", writer =>
        {
            writer.WriteString("kind", kind);
            writer.Text("text", text.Replace(value));
            writer.Number("count", count);
            WriteDouble(writer, "number", number);
        }, BaleCoreJson.Default.String));
    }

    /// <summary>Each value as a plan id that is safe to show or log, or null.</summary>
    public static string?[] MetadataIds(string?[] values)
    {
        var text = new LoneSurrogates();
        return BaleCoreNative.Call("playback_stats.metadata_ids", Array.ConvertAll(values, value => text.Replace(value)!),
            BaleCoreJson.Default.StringArray, BaleCoreJson.Default.StringArray);
    }

    private static (string Label, string Value)[] Rows(PlaybackStatsRowDto[] rows, LoneSurrogates text) =>
        Array.ConvertAll(rows, row => (row.Label, text.Restore(row.Value)!));

    private static void WriteStats(Utf8JsonWriter writer, PlaybackStats stats, LoneSurrogates text)
    {
        writer.Text("backend_display_name", text.Replace(stats.BackendDisplayName));
        writer.Text("backend_route", text.Replace(stats.BackendRoute));
        writer.Text("play_method", text.Replace(stats.PlayMethod));
        writer.Text("container", text.Replace(stats.Container));
        writer.Strings("notes", stats.Notes.Select(note => text.Replace(note)!));
        writer.Text("subtitles", text.Replace(stats.Subtitles));
        WriteDouble(writer, "playback_rate", stats.PlaybackRate);
        writer.Text("phase", stats.Phase?.ToString());
        writer.Number("estimated_bandwidth_bps", stats.EstimatedBandwidthBps);
        writer.Number("dropped_frames", stats.DroppedFrames);
        // The smoothness readout's texts are its own (PlaybackSmoothnessSnapshot).
        writer.Text("missed_text", stats.Smoothness is { MissedFrames: not null } smoothness ? smoothness.MissedText : null);
        writer.Number("stalls", stats.Smoothness?.Stalls);
        writer.Text("playback_time_text", stats.Smoothness?.PlaybackTimeText);
        writer.Text("delivery", text.Replace(stats.Delivery));
        writer.Text("video_decoder_name", text.Replace(stats.VideoDecoderName));
        writer.Text("audio_decoder_name", text.Replace(stats.AudioDecoderName));
        writer.Text("video_codec", text.Replace(stats.VideoCodec));
        writer.Text("resolution", text.Replace(stats.Resolution));
        WriteDouble(writer, "frame_rate", stats.FrameRate);
        writer.Text("hdr_mode", text.Replace(stats.HdrMode));
        writer.Text("audio_codec", text.Replace(stats.AudioCodec));
        writer.Number("audio_channel_count", stats.AudioChannelCount);
        writer.Text("source", text.Replace(stats.Source));
        writer.Number("media_bitrate_bps", stats.MediaBitrateBps);
        writer.WriteNumber("buffering_count", stats.BufferingCount);
        writer.Double("buffering_seconds", stats.BufferingSeconds);
    }

    private static void WriteDisplay(Utf8JsonWriter writer, PlaybackStatsDisplay? display, LoneSurrogates text)
    {
        if (display is null)
        {
            writer.WriteNull("display");
            return;
        }
        writer.WriteStartObject("display");
        writer.Text("mode", text.Replace(display.Mode));
        writer.Text("hdr_output", text.Replace(display.HdrOutput));
        writer.Text("tone_map", text.Replace(display.ToneMap));
        writer.Text("engine", text.Replace(display.Engine));
        writer.Number("late_frames", display.LateFrames);
        writer.WriteEndObject();
    }

    /// <summary>The members of a plan that the stats and Info rules read, and no others.</summary>
    private static void WritePlan(Utf8JsonWriter writer, PlaybackPlan plan, LoneSurrogates? texts = null)
    {
        var text = texts ?? new LoneSurrogates();
        writer.WriteStartObject("plan");
        writer.Text("delivery", text.Replace(plan.Delivery));
        writer.Text("decision_reason", text.Replace(plan.DecisionReason));
        writer.Text("requested_media_file_id", text.Replace(plan.RequestedMediaFileId));
        writer.Text("effective_media_file_id", text.Replace(plan.EffectiveMediaFileId));
        if (plan.Stream is { } stream)
        {
            writer.WriteStartObject("stream");
            writer.Text("protocol", text.Replace(stream.Protocol));
            writer.WriteEndObject();
        }
        if (plan.Source is { } source)
        {
            writer.WriteStartObject("source");
            writer.Text("container", text.Replace(source.Container));
            writer.Text("video_codec", text.Replace(source.VideoCodec));
            writer.Text("video_profile", text.Replace(source.VideoProfile));
            writer.Text("audio_codec", text.Replace(source.AudioCodec));
            writer.Text("dynamic_range", text.Replace(source.DynamicRange));
            writer.Number("audio_channels", source.AudioChannels);
            writer.Number("bit_depth", source.BitDepth);
            writer.Number("width", source.Width);
            writer.Number("height", source.Height);
            writer.Number("dolby_vision_profile", source.DolbyVisionProfile);
            writer.WriteEndObject();
        }
        if (plan.EffectiveRecipe is { } recipe)
        {
            writer.WriteStartObject("effective_recipe");
            writer.Text("video_codec", text.Replace(recipe.VideoCodec));
            writer.Text("audio_codec", text.Replace(recipe.AudioCodec));
            writer.Text("dynamic_range", text.Replace(recipe.DynamicRange));
            writer.Number("audio_channels", recipe.AudioChannels);
            writer.Number("height", recipe.Height);
            writer.Number("bitrate_kbps", recipe.BitrateKbps);
            writer.WriteEndObject();
        }
        writer.WriteStartArray("degradation_warnings");
        foreach (var warning in plan.DegradationWarnings ?? [])
        {
            writer.WriteStartObject();
            writer.Text("code", text.Replace(warning?.Code));
            writer.WriteEndObject();
        }
        writer.WriteEndArray();
        writer.WriteStartArray("transformations");
        foreach (var transformation in plan.Transformations ?? [])
        {
            writer.WriteStartObject();
            writer.Text("name", text.Replace(transformation.Name));
            writer.Text("executor", text.Replace(transformation.Executor));
            writer.WriteEndObject();
        }
        writer.WriteEndArray();
        writer.WriteEndObject();
    }

    /// <summary>
    /// The version label's members (<c>formatting::version_labels::compact_label</c>) of the plan's two files. Rust decides
    /// whether they name a swap; the title's other versions stay here, because the stats are read again every second.
    /// </summary>
    private static void WriteSwapVersions(Utf8JsonWriter writer, PlaybackPlan plan, IReadOnlyList<FileVersion>? versions)
    {
        var requested = plan.RequestedMediaFileId?.Trim();
        var effective = plan.EffectiveMediaFileId?.Trim();
        writer.WriteStartArray("versions");
        if (requested != effective)
        {
            foreach (var version in versions ?? [])
            {
                if (version.FileId is null || version.FileId != requested && version.FileId != effective) continue;
                writer.WriteStartObject();
                writer.Text("file_id", version.FileId);
                writer.Text("resolution", version.Resolution);
                writer.Text("codec_video", version.CodecVideo);
                if (version.Hdr is { } hdr) writer.WriteBoolean("hdr", hdr);
                writer.Server("video_tracks", version.VideoTracks);
                writer.WriteEndObject();
            }
        }
        writer.WriteEndArray();
    }

    private static void WriteDouble(Utf8JsonWriter writer, string name, double? value)
    {
        if (value is { } number) writer.Double(name, number);
        else writer.WriteNull(name);
    }
}
