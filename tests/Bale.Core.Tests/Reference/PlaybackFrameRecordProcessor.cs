using Bale.Core.Playback;

// The C# originals, before the Rust port (docs/rust-port.md), for differential tests only.
namespace Bale.Core.Tests.Reference;


/// <summary>
/// Processes a native observer's ordered timeline without retaining WinRT objects. The caller
/// serializes record processing and reads.
/// </summary>
internal sealed class PlaybackFrameRecordProcessor
{
    private readonly PlaybackFrameDeliveryMeter _meter;

    public PlaybackFrameRecordProcessor(bool collectAheadStatistics = false)
    {
        _meter = new(collectAheadStatistics);
    }

    public void Process(in PlaybackFrameRecord record)
    {
        switch (record.Kind)
        {
            case 1:
                var timestamp = TimeSpan.FromTicks(record.Timestamp);
                var duration = TimeSpan.FromTicks(record.Duration);
                var position = TimeSpan.FromTicks(record.Position);
                _meter.Observe(timestamp, duration, position, (record.Flags & 1) != 0,
                    (record.Flags & 2) != 0, (long)record.NowMilliseconds);
                break;
            case 2:
                _meter.InvalidateTimeline();
                break;
            case 3:
            case 4:
                _meter.SetSeeking(record.Kind == 3);
                break;
        }
    }

    /// <param name="nowMilliseconds">The same Stopwatch/QPC-millisecond clock used by native records.</param>
    public PlaybackFrameDeliverySnapshot? Read(TimeSpan position, long nowMilliseconds) =>
        _meter.Read(position, nowMilliseconds);
}
