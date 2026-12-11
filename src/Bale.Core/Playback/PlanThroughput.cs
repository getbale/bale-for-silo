using Bale.Core.Native;

namespace Bale.Core.Playback;

/// <summary>
/// One plan's media throughput, the <c>plan_summary</c> <c>throughput_kbps</c> and a lowering's
/// <c>observed_throughput_kbps</c> (silo-server buffering-quality design, "Playback samples").
/// Delegates windowing and rate rules to Rust (<c>native/bale-core/src/throughput.rs</c>).
/// </summary>
public sealed class PlanThroughput
{
    public const int MinKbps = 100;
    public const int MaxKbps = 1_000_000;
    /// <summary>Less receiving time than this measures nothing (a short burst reads well above the link).</summary>
    public const double MinReceivingMs = 1_000;
    /// <summary>A window closes at the first call this long after it opened (Apple's once-a-second tick).</summary>
    public const long WindowMs = 1_000;
    /// <summary>A window longer than this stays out of the rate (Apple's <c>maxTickIntervalMs</c>).</summary>
    public const long MaxWindowMs = 3_000;

    private object? _source;
    private NativePlanThroughputState _state;

    /// <summary>A new plan: nothing measured yet, and the next stream observed is only a baseline.</summary>
    public void Reset()
    {
        _source = null;
        BaleCoreThroughput.ResetPlan(ref _state);
    }

    /// <summary>
    /// Takes <paramref name="source"/>'s cumulative body-byte count at wall-clock <paramref name="nowMs"/>
    /// (<see cref="Environment.TickCount64"/>).
    /// </summary>
    public void Observe(object source, long downloadedBytes, long nowMs)
    {
        ArgumentNullException.ThrowIfNull(source);
        var sameSource = ReferenceEquals(source, _source);
        _source = source;
        BaleCoreThroughput.ObservePlan(ref _state, sameSource, downloadedBytes, nowMs);
    }

    /// <summary>The plan's rate in kbps, or null with under 1,000 ms receiving or outside 100–1,000,000.</summary>
    public int? Kbps => BaleCoreThroughput.PlanKbps(in _state);

    /// <summary>
    /// A reader with a full buffer receives at the playback rate. True when Auto's 80% of <paramref name="kbps"/>
    /// (silo-server StreamBudgetKbpsV3) would refuse the bitrate the plan just played without a stall: such a sample,
    /// kept by the server, would lower the same file's next plan.
    /// </summary>
    public static bool PlaybackPaced(int kbps, int? deliveredKbps, int stalls) =>
        stalls == 0 && deliveredKbps is { } delivered && kbps * 0.8 < delivered;

    /// <summary>Body bytes counted for this plan, in closed windows (tests and stats).</summary>
    public long Bytes => _state.Bytes;
}
