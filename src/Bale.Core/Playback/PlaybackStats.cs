using System.Globalization;
using Bale.Core.Api.Models;
using Bale.Core.Native;

namespace Bale.Core.Playback;

/// <summary>The playback phase the Stats tab's "Playback status" row names (Apple's playerStatsPhase labels).</summary>
public enum PlaybackStatsPhase
{
    Loading,
    Playing,
    Paused,
    Seeking,
    Rebuffering,
    Ended,
    Error,
}

/// <summary>One section of the Stats tab: Apple's id (playback, stream or engine), its title and its label/value rows.</summary>
public sealed record PlaybackStatsSection(string Id, string Title, IReadOnlyList<(string Label, string Value)> Rows);

/// <summary>Display and engine readings supplied by the player to the Options shelf.</summary>
public sealed record PlaybackStatsDisplay(string? Mode, string? HdrOutput, string? ToneMap, string? Engine, long? LateFrames);

/// <summary>
/// An engine-independent, immutable readout for the Options panel's Stats tab and the debug overlay.
/// The Stats tab is Apple's tvOS panel (PlaybackStatsPanel.swift, PlaybackStats.swift): Playback, Stream and Engine, with
/// Apple's English labels and value formats (owner, 2026-11-27). A row Bale cannot measure is left out, never faked.
/// The rows, labels and plan decisions are Rust's (native/bale-core/src/playback_stats/): one call per view, per plan.
/// </summary>
public sealed record PlaybackStats
{
    public string? BackendDisplayName { get; init; }
    public string? BackendRoute { get; init; }
    /// <summary>Playback: how the file reaches the device, in viewer terms ("Direct play").</summary>
    public string? PlayMethod { get; init; }
    /// <summary>Playback: the file's container, as Apple names it ("MKV").</summary>
    public string? Container { get; init; }
    /// <summary>Diagnostics: the decision reason, then the version swap and the server's warnings, one line each.</summary>
    public IReadOnlyList<string> Notes { get; init; } = [];
    /// <summary>Playback: the selected subtitle track, or "Off".</summary>
    public string? Subtitles { get; init; }
    /// <summary>Playback rate: shown only while it is not 1×.</summary>
    public double? PlaybackRate { get; init; }
    /// <summary>Stream: the playback phase.</summary>
    public PlaybackStatsPhase? Phase { get; init; }
    /// <summary>Stream: network throughput, the throughput meter's estimate (never the media bitrate).</summary>
    public long? EstimatedBandwidthBps { get; init; }
    /// <summary>Stream: the engine's dropped-frame count; null where the route does not measure it.</summary>
    public long? DroppedFrames { get; init; }
    /// <summary>Stream: Missed frames, Bale's smoothness measure (engine drops plus stall equivalents).</summary>
    public PlaybackSmoothnessSnapshot? Smoothness { get; init; }
    /// <summary>Engine: the server's delivery, as Apple names it ("Server Remux HLS").</summary>
    public string? Delivery { get; init; }
    /// <summary>Engine: the decoders in use, for Video and Audio.</summary>
    public string? VideoDecoderName { get; init; }
    public string? AudioDecoderName { get; init; }
    /// <summary>Playback › Video: the codec id, shown as Apple labels it ("HEVC").</summary>
    public string? VideoCodec { get; init; }
    /// <summary>Playback › Video: the picture size, "3840×2160" (see <see cref="Dimensions"/>).</summary>
    public string? Resolution { get; init; }
    public double? FrameRate { get; init; }
    /// <summary>Playback › Dynamic range: "SDR", "HDR10", "Dolby Vision"...</summary>
    public string? HdrMode { get; init; }
    /// <summary>Playback › Audio: the codec id (shown as "EAC3") and the channel count (shown as "5.1").</summary>
    public string? AudioCodec { get; init; }
    public long? AudioChannelCount { get; init; }
    /// <summary>The server's decision text ("Direct play (above max resolution)"), which the Info pane shows.</summary>
    public string? Decision { get; init; }
    /// <summary>Debug overlay only: the file's own description (Apple's Source row names a host, which Bale never shows).</summary>
    public string? Source { get; init; }
    /// <summary>Debug overlay only.</summary>
    public long? MediaBitrateBps { get; init; }
    public int BufferingCount { get; init; }
    public double BufferingSeconds { get; init; }

    /// <summary>
    /// The Stats tab (every build): Apple's three sections in order, Playback, Stream and Engine. A section without rows is
    /// left out, as tvOS leaves it out.
    /// </summary>
    public IReadOnlyList<PlaybackStatsSection> OfficialSections() => BaleCorePlaybackStats.Sections(this);

    /// <summary>The Options shelf's unnamed pages, kept within their stream, health and display groups.</summary>
    public IReadOnlyList<(string Label, string Value)[]> ShelfPages(PlaybackStatsDisplay? display = null) =>
        BaleCorePlaybackStats.ShelfPages(this, display);

    /// <summary>The debug overlay's flat rows: the official rows, then Bale's own diagnostics (the overlay adds its extras).</summary>
    public IReadOnlyList<(string Label, string Value)> HudRows() => BaleCorePlaybackStats.HudRows(this);

    /// <summary>A picture size, "3840×2160": Apple's dimension label, with the multiplication sign.</summary>
    public static string Dimensions(int width, int height) => string.Create(CultureInfo.InvariantCulture, $"{width}×{height}");

    // One label each, for checks of a single rule; the views above never ask for them one by one.

    /// <summary>Apple's video codec names ("HEVC", "H.264", "AV1"...). A codec it does not name shows in capitals.</summary>
    public static string? VideoCodecLabel(string? codec) => BaleCorePlaybackStats.Label("video_codec", codec);

    /// <summary>Apple's audio codec names (TrackLabels.audioCodec): "EAC3", "AAC", "TrueHD"... Others show in capitals.</summary>
    public static string? AudioCodecLabel(string? codec) => BaleCorePlaybackStats.Label("audio_codec", codec);

    /// <summary>Apple's channel layouts: "Mono", "Stereo", "5.1", "7.1", otherwise a count ("3 channels").</summary>
    public static string? ChannelLayoutLabel(long? channels) => BaleCorePlaybackStats.Label("channels", count: channels);

    /// <summary>A frame rate as Apple shows it: at most three decimals, trailing zeros dropped ("23.976 fps", "24 fps").</summary>
    public static string? FrameRateLabel(double? fps) => BaleCorePlaybackStats.Label("frame_rate", number: fps);

    /// <summary>A playback rate as Apple shows it: "1×", "1.25×".</summary>
    public static string RateLabel(double rate) => BaleCorePlaybackStats.Label("rate", number: rate)!;

    public static string? PhaseLabel(PlaybackStatsPhase? phase) => BaleCorePlaybackStats.Label("phase", phase?.ToString());

    /// <summary>Apple's delivery labels for the server's delivery ids; another id shows with its underscores as spaces.</summary>
    public static string? DeliveryText(string? delivery) => BaleCorePlaybackStats.Label("delivery", delivery);

    /// <summary>Apple's play method: direct play, or the server's remux or transcode.</summary>
    public static string? PlayMethodText(string? delivery) => BaleCorePlaybackStats.Label("play_method", delivery);

    /// <summary>Apple's container names ("MKV", "MPEG-TS", "MOV", "MP4"); another container shows as the server names it.</summary>
    public static string? ContainerText(string? container) => BaleCorePlaybackStats.Label("container", container);

    /// <summary>A runtime readout (codec name) on one line, at most <paramref name="maxLength"/> characters.</summary>
    public static string? CompactValue(string? text, int maxLength = 80)
    {
        if (text is null) return null;
        var line = string.Join(" ", text.Split((char[]?)null, StringSplitOptions.RemoveEmptyEntries));
        return line.Length <= maxLength ? line : line[..(maxLength - 3)] + "...";
    }

    public static string FormatBitrate(long bps) => BaleCorePlaybackStats.Label("bitrate", count: bps)!;

    /// <summary>
    /// Copy only diagnostic metadata, never the plan's stream URL, headers or credentials.
    /// <paramref name="versions"/> are the title's file versions, to name a version swap.
    /// </summary>
    public static PlaybackStats FromPlan(PlaybackPlan plan, bool? isHls = null, IReadOnlyList<FileVersion>? versions = null)
    {
        var facts = BaleCorePlaybackStats.PlanFacts(plan, isHls, versions);
        return new()
        {
            BackendRoute = facts.BackendRoute,
            PlayMethod = facts.PlayMethod,
            Container = facts.Container,
            Delivery = facts.Delivery,
            Notes = facts.Notes,
            FrameRate = ResolveFrameRate(plan, facts.Hls, null),
            HdrMode = facts.HdrMode,
            Decision = facts.Decision,
            Source = facts.Source,
            MediaBitrateBps = facts.MediaBitrateBps,
        };
    }

    // silo-server preserves frame timing when transcoding (no -r/fps filter). Windows' HLS track
    // encoding properties can report a placeholder, so use the recipe/source instead.
    public static double? ResolveFrameRate(PlaybackPlan? plan, bool isHls, double? trackFrameRate) => isHls
        ? plan?.EffectiveRecipe?.FrameRate ?? plan?.Source?.FrameRate
        : trackFrameRate ?? plan?.Source?.FrameRate;

    /// <summary>
    /// Readable text for silo-server's plan decision_reason (internal/playback/plan_v3.go), in Bale's wording; null for the
    /// ordinary direct-play reason. Unknown codes show with underscores as spaces.
    /// </summary>
    public static string? DescribeDecisionReason(string? code) => BaleCorePlaybackStats.Label("decision_reason", code);

    /// <summary>
    /// Names the version the server played instead of the one asked for, "1080P version instead of 4K · DV"; null when the
    /// plan played the requested file or names none.
    /// </summary>
    public static string? DescribeVersionSwap(PlaybackPlan plan, IReadOnlyList<FileVersion>? versions) =>
        BaleCorePlaybackStats.PlanFacts(plan, isHls: null, versions).VersionSwap;
}
