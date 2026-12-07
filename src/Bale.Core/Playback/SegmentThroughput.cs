using Bale.Core.Native;

namespace Bale.Core.Playback;

/// <summary>
/// On HLS, the rate the playing plan's segments arrived at while they were arriving: the buffering controller's evidence
/// of a slow link there, and the figure a lowering sends as <c>observed_throughput_kbps</c> (silo-server buffering-quality
/// design, "Slow-link evidence"; silo-apple 3709c5fb <c>RelayPlanThroughput</c>).
/// Delegates delta accumulation and rate rules to Rust (<c>native/bale-core/src/throughput.rs</c>).
/// </summary>
public sealed class SegmentThroughput
{
    private object? _source;
    private NativeSegmentThroughputState _state;

    /// <summary>A new plan: nothing measured yet; the stream that played the old one goes on from where it was.</summary>
    public void Reset() => BaleCoreThroughput.ResetSegment(ref _state);

    /// <summary>Takes <paramref name="source"/>'s running transfer totals (<see cref="MediaProgressiveStream.BodyTransfer"/>).</summary>
    public void Observe(object source, long transferBytes, TimeSpan transferTime)
    {
        ArgumentNullException.ThrowIfNull(source);
        var sameSource = ReferenceEquals(source, _source);
        _source = source;
        BaleCoreThroughput.ObserveSegment(ref _state, sameSource, transferBytes, transferTime.Ticks);
    }

    /// <summary>
    /// The plan's rate in kbps, or null with under a second of receiving or outside 100–1,000,000 (the bounds the server
    /// takes, as for <see cref="PlanThroughput"/>).
    /// </summary>
    public int? Kbps => BaleCoreThroughput.SegmentKbps(in _state);

    /// <summary>Segment body bytes counted for this plan (tests and stats).</summary>
    public long Bytes => _state.Bytes;

    /// <summary>The time those bytes spent arriving (tests and stats).</summary>
    public TimeSpan Time => TimeSpan.FromMicroseconds(_state.Us);
}
