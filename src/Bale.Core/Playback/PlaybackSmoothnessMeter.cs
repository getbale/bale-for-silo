using System.Globalization;
using Bale.Core.Native;

namespace Bale.Core.Playback;

/// <summary>
/// Playback smoothness (owner, 2026-11-22): renderer drops plus frames lost while the clock waits for data. The film
/// feeds it (native/bale-core/src/film_order/watch.rs), from real engine events; a page makes one and reads it.
/// </summary>
public sealed unsafe class PlaybackSmoothnessMeter
{
    private readonly SmoothnessHandle _handle;

    /// <summary>For a film.</summary>
    internal SmoothnessHandle Handle => _handle;

    public PlaybackSmoothnessMeter()
    {
        BaleCoreMeters.EnsureLoaded();
        _handle = BaleCoreMeters.bale_core_smoothness_create();
    }

    public PlaybackSmoothnessSnapshot Read(double seconds, double? framesPerSecond)
    {
        NativeSmoothnessSnapshot snapshot = default;
        if (BaleCoreMeters.bale_core_smoothness_read(
                _handle,
                seconds,
                framesPerSecond ?? 0,
                Convert.ToByte(framesPerSecond.HasValue),
                &snapshot) == 0)
        {
            throw new InvalidOperationException("bale_core_smoothness_read failed.");
        }
        return snapshot.ToManaged();
    }
}

public readonly record struct PlaybackSmoothnessSnapshot(ulong DroppedFrames, double? MissedFrames, double? MissedPercent,
    long Stalls, double StalledSeconds, double LongestStallSeconds, long RecentStalls, double RecentStalledSeconds,
    long NetworkStalls, double NetworkStalledSeconds, double WallSeconds, double MediaSeconds, double ActiveSeconds = 0)
{
    public string MissedText => MissedFrames is { } missed && MissedPercent is { } percent
        ? string.Create(CultureInfo.InvariantCulture, $"{Math.Round(missed, MidpointRounding.AwayFromZero):0} ({percent:0.0}%)") : "unavailable";

    public string StallsText => string.Create(CultureInfo.InvariantCulture,
        $"{Stalls} · {StalledSeconds * 1000:0} ms · longest {LongestStallSeconds * 1000:0} ms · last 10 s {RecentStalls}/{RecentStalledSeconds * 1000:0} ms · network {NetworkStalls}/{NetworkStalledSeconds * 1000:0} ms · decoder {Stalls - NetworkStalls}/{Math.Max(0, StalledSeconds - NetworkStalledSeconds) * 1000:0} ms");

    public string PlaybackTimeText => string.Create(CultureInfo.InvariantCulture, $"{WallSeconds:0.0} s for {MediaSeconds:0.0} s of media");
}
