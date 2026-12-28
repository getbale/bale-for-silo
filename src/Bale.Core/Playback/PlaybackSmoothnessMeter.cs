using System.Globalization;
using Bale.Core.Native;

namespace Bale.Core.Playback;

/// <summary>
/// Playback smoothness (owner, 2026-11-22): renderer drops plus frames lost while the clock waits for data.
/// Times are monotonic seconds. Feed real engine events, not an expected-fps/position polling heuristic.
/// No sample/frame observer is needed; only state changes and the backend's existing state poll touch this meter.
/// </summary>
public sealed unsafe class PlaybackSmoothnessMeter
{
    private readonly SmoothnessHandle _handle;

    /// <summary>For a film, which feeds the meter itself.</summary>
    internal SmoothnessHandle Handle => _handle;

    public PlaybackSmoothnessMeter()
    {
        BaleCoreMeters.EnsureLoaded();
        _handle = BaleCoreMeters.bale_core_smoothness_create();
    }

    /// <summary>Debug consumers can tag each completed stall without recording per-frame history.</summary>
    public event Action<PlaybackStall>? StallCompleted;

    /// <summary>A replacement source keeps this playback's totals, with new preroll and counter baselines.</summary>
    public void BeginMount(double seconds)
    {
        NativePlaybackStall stall = default;
        if (BaleCoreMeters.bale_core_smoothness_begin_mount(_handle, seconds, &stall) != 0)
            StallCompleted?.Invoke(stall.ToManaged());
    }

    public void Observe(PlaybackSmoothnessEvent kind, double seconds, bool network = false)
    {
        NativePlaybackStall stall = default;
        if (BaleCoreMeters.bale_core_smoothness_observe(_handle, (int)kind, seconds, Convert.ToByte(network), &stall) != 0)
            StallCompleted?.Invoke(stall.ToManaged());
    }

    /// <summary>Read the engine counter before pause/seek commands too: MF restarts it at these boundaries.</summary>
    public void ObserveDropped(ulong dropped) =>
        BaleCoreMeters.bale_core_smoothness_observe_dropped(_handle, dropped);

    /// <summary>Accumulates media advanced; seek targets are new baselines, never watched media.</summary>
    public void ObservePosition(double position) =>
        BaleCoreMeters.bale_core_smoothness_observe_position(_handle, position);

    public void NoteNetworkWait(bool network) =>
        BaleCoreMeters.bale_core_smoothness_note_network_wait(_handle, Convert.ToByte(network));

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

public enum PlaybackSmoothnessEvent { Play, Playing, Waiting, BufferingStarted, BufferingEnded, Pause, Seeking, Seeked, Ended }

public readonly record struct PlaybackStall(double StartSeconds, double EndSeconds, bool Network)
{
    public double DurationSeconds => EndSeconds - StartSeconds;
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
