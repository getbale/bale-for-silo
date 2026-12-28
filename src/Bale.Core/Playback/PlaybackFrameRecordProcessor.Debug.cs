#if DEBUG_SERVER
using Bale.Core.Native;

namespace Bale.Core.Playback;

/// <summary>
/// Processes a native observer's ordered timeline without retaining WinRT objects, for the debug probes that still play in
/// C#. The caller serializes record processing and reads. Implemented in Rust (native/bale-core/src/frames.rs).
/// </summary>
public sealed unsafe class PlaybackFrameRecordProcessor
{
    private readonly FramesHandle _handle;

    public PlaybackFrameRecordProcessor(bool collectAheadStatistics = false)
    {
        BaleCoreMeters.EnsureLoaded();
        _handle = BaleCoreMeters.bale_core_frames_create(collectAheadStatistics ? (byte)1 : (byte)0);
    }

    public void Process(in PlaybackFrameRecord record)
    {
        var native = new NativeFrameRecord
        {
            Kind = record.Kind, Flags = record.Flags, NowMilliseconds = record.NowMilliseconds,
            Timestamp = record.Timestamp, Duration = record.Duration, Position = record.Position,
        };
        BaleCoreMeters.bale_core_frames_process(_handle, &native, 1);
    }

    /// <param name="nowMilliseconds">The same Stopwatch/QPC-millisecond clock used by native records.</param>
    public PlaybackFrameDeliverySnapshot? Read(TimeSpan position, long nowMilliseconds)
    {
        NativeDeliverySnapshot native;
        return BaleCoreMeters.bale_core_frames_read(_handle, position.Ticks, nowMilliseconds, &native) != 0
            ? BaleCoreMeters.FromNative(native) : null;
    }
}

/// <summary>
/// Decoded video sample delivery, not rendering. A late frame has a presentation timestamp behind the player clock when
/// delivered. Display cadence and actual renderer drops are not measured.
/// </summary>
/// <param name="DeliveredAheadSeconds">Last delivered sample end minus the clock, not a renderer queue depth.</param>
/// <param name="TotalFramesDelivered">Observed video samples, including preroll/non-playing delivery, excluding seeks.</param>
/// <param name="MinDeliveredAheadSeconds">Optional minimum horizon at delivery, with the same exclusions as late frames.</param>
/// <param name="MedianDeliveredAheadSeconds">Optional median horizon at delivery, not a renderer queue depth.</param>
public sealed record PlaybackFrameDeliverySnapshot(long LateFrames, int RecentLateFrames, double? DeliveredAheadSeconds,
    long TotalFramesDelivered = 0, double? MinDeliveredAheadSeconds = null, double? MedianDeliveredAheadSeconds = null)
{
    private const double RecentWindowSeconds = 10;
    public double RecentLateFramesPerSecond => RecentLateFrames / RecentWindowSeconds;
}

/// <param name="Kind">1 = video sample, 2 = Starting, 3 = seeking on, 4 = seeking off.</param>
/// <param name="Flags">Bit 0 = playing, bit 1 = discontinuous, bit 2 = no player clock (an engine observer before
/// its clock was attached: Position 0, never playing).</param>
/// <param name="NowMilliseconds">Stopwatch/QPC milliseconds, not Environment.TickCount64.</param>
/// <param name="Timestamp">Sample PTS in 100 ns ticks.</param>
/// <param name="Duration">Sample duration in 100 ns ticks.</param>
/// <param name="Position">Player position at delivery in 100 ns ticks.</param>
public readonly record struct PlaybackFrameRecord(uint Kind, uint Flags, double NowMilliseconds,
    long Timestamp = 0, long Duration = 0, long Position = 0);
#endif
