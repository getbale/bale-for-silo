using System.Globalization;
using Bale.Core.Detail;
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

/// <summary>Display and engine readings supplied by the player to the Options shelf.</summary>
public sealed record PlaybackStatsDisplay(string? Mode, string? HdrOutput, string? ToneMap, string? Engine, long? LateFrames);

/// <summary>
/// An engine-independent, immutable readout for the Options panel's Stats tab and the debug overlay.
/// The rows, their labels and what a plan says are Rust's (native/bale-core/src/playback_stats/), and so are the shelf's pages.
/// A row that Bale can't measure is left out, never faked.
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

    /// <summary>The debug overlay's flat rows: those of Apple's Stats tab, then Bale's own diagnostics (the overlay adds its extras).</summary>
    public IReadOnlyList<(string Label, string Value)> HudRows() => BaleCorePlaybackStats.HudRows(this);

    /// <summary>A picture size, "3840×2160": Apple's dimension label, with the multiplication sign.</summary>
    public static string Dimensions(int width, int height) => string.Create(CultureInfo.InvariantCulture, $"{width}×{height}");

    /// <summary>A runtime readout (codec name) on one line, at most <paramref name="maxLength"/> characters.</summary>
    public static string? CompactValue(string? text, int maxLength = 80)
    {
        if (text is null) return null;
        var line = string.Join(" ", text.Split((char[]?)null, StringSplitOptions.RemoveEmptyEntries));
        return line.Length <= maxLength ? line : line[..(maxLength - 3)] + "...";
    }

    /// <summary>
    /// Copy only diagnostic metadata, never the plan's stream URL, headers or credentials.
    /// <paramref name="files"/> are the title's, to name a version swap.
    /// </summary>
    public static PlaybackStats FromPlan(PlaybackPlan plan, bool? isHls = null, TitleFiles? files = null)
    {
        var facts = BaleCorePlaybackStats.PlanFacts(plan, isHls, files);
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
}
