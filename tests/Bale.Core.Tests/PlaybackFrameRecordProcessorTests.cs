using Bale.Core.Playback;

namespace Bale.Core.Tests;

/// <summary>The trace of late frames is Rust's alone: native/bale-core/src/frames/tests.rs.</summary>
public class PlaybackFrameRecordProcessorTests
{
    [Fact]
    public void SamplesAreProcessedInDeliveryOrderAndReadsUseTheSameClock()
    {
        var processor = new PlaybackFrameRecordProcessor();
        Assert.Null(processor.Read(TimeSpan.Zero, 1000));
        processor.Process(Sample(1000, 200, 200));
        processor.Process(Sample(1040, 240, 250));
        processor.Process(Sample(1080, 280, 280));

        var snapshot = processor.Read(Ms(280), 1090)!;
        Assert.Equal(3, snapshot.TotalFramesDelivered);
        Assert.Equal(1, snapshot.LateFrames);
        Assert.Equal(1, snapshot.RecentLateFrames);
        Assert.Equal(0.04, snapshot.DeliveredAheadSeconds);
        Assert.Equal(0, processor.Read(Ms(280), 11040)!.RecentLateFrames);
        Assert.Equal(1, processor.Read(Ms(280), 11040)!.LateFrames);
    }

    [Fact]
    public void StartingResetsTheTimelineButPreservesMountTotals()
    {
        var processor = new PlaybackFrameRecordProcessor();
        processor.Process(Sample(1000, 100, 120));
        processor.Process(Sample(1040, 140, 160));
        processor.Process(new(2, 0, 1080));
        var reset = processor.Read(Ms(200), 1080)!;
        Assert.Null(reset.DeliveredAheadSeconds);
        Assert.Equal(2, reset.TotalFramesDelivered);
        Assert.Equal(1, reset.LateFrames);

        processor.Process(Sample(1120, 180, 200));
        Assert.Equal(1, processor.Read(Ms(200), 1120)!.LateFrames);
        processor.Process(Sample(1160, 220, 240));
        Assert.Equal(2, processor.Read(Ms(240), 1160)!.LateFrames);
    }

    [Fact]
    public void SeekingMarkersSuppressSamples()
    {
        var processor = new PlaybackFrameRecordProcessor();
        processor.Process(Sample(1000, 100, 120));
        processor.Process(Sample(1040, 140, 160));
        processor.Process(new(3, 0, 1050));
        processor.Process(Sample(1080, 180, 200));
        processor.Process(new(2, 0, 1090));
        processor.Process(Sample(1120, 220, 240));
        Assert.Equal(2, processor.Read(Ms(240), 1120)!.TotalFramesDelivered);
        Assert.Null(processor.Read(Ms(240), 1120)!.DeliveredAheadSeconds);

        processor.Process(new(4, 0, 1130));
        processor.Process(Sample(1160, 260, 280));
        Assert.Equal(1, processor.Read(Ms(280), 1160)!.LateFrames);
        processor.Process(Sample(1200, 300, 320));
        Assert.Equal(4, processor.Read(Ms(320), 1200)!.TotalFramesDelivered);
        Assert.Equal(2, processor.Read(Ms(320), 1200)!.LateFrames);
    }

    [Theory]
    [InlineData(0u, 0)] // Not playing.
    [InlineData(1u, 1)] // Playing, continuous.
    [InlineData(3u, 0)] // Playing, discontinuous.
    public void PlayingAndDiscontinuousFlagsReachTheMeter(uint flags, long late)
    {
        var processor = new PlaybackFrameRecordProcessor();
        processor.Process(Sample(1000, 100, 120));
        processor.Process(Sample(1040, 140, 160) with { Flags = flags });
        Assert.Equal(late, processor.Read(Ms(160), 1040)!.LateFrames);
        Assert.Equal(2, processor.Read(Ms(160), 1040)!.TotalFramesDelivered);
    }

    private static PlaybackFrameRecord Sample(double now, double pts, double position) =>
        new(1, 1, now, Ms(pts).Ticks, Ms(40).Ticks, Ms(position).Ticks);

    private static TimeSpan Ms(double milliseconds) => TimeSpan.FromMilliseconds(milliseconds);
}
