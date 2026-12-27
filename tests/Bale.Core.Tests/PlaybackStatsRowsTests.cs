using Bale.Core.Playback;

namespace Bale.Core.Tests;

/// <summary>
/// The debug overlay's rows: those of Apple's Stats tab with its labels and formats (owner, 2026-11-27), then Bale's own, and no
/// row for a value that Bale doesn't measure.
/// </summary>
public class PlaybackStatsRowsTests
{
    private static PlaybackStats Full() => new()
    {
        BackendDisplayName = "Bale Engine",
        BackendRoute = "Bale Direct",
        PlayMethod = "Direct play",
        Container = "MKV",
        Notes = ["container not supported"],
        Subtitles = "English",
        Phase = PlaybackStatsPhase.Playing,
        EstimatedBandwidthBps = 12_300_000,
        DroppedFrames = 2,
        Smoothness = new PlaybackSmoothnessSnapshot(2, 20, 2.5, 1, 0.3, 0.3, 1, 0.3, 0, 0, 10, 9.7),
        Delivery = "Server Remux HLS",
        VideoDecoderName = "Media Foundation (FullySupported)",
        AudioDecoderName = "FFmpeg (AAC)",
        VideoCodec = "hevc",
        Resolution = PlaybackStats.Dimensions(3840, 2160),
        FrameRate = 23.976023,
        HdrMode = "HDR10",
        AudioCodec = "eac3",
        AudioChannelCount = 6,
        Decision = "Direct play (container not supported)",
        Source = "mkv · hevc · 3840x2160",
        MediaBitrateBps = 19_000_000,
        BufferingCount = 3,
        BufferingSeconds = 2.5,
    };

    [Fact]
    public void TheRowsOfApplesStatsTabComeBeforeBalesOwn() => Assert.Equal(new (string, string)[]
    {
        ("Playback", "Direct play · MKV"),
        ("Video", "HEVC · 3840×2160 · 23.976 fps"),
        ("Dynamic range", "HDR10"),
        ("Audio", "EAC3 5.1"),
        ("Subtitles", "English"),
        ("Diagnostics", "Container not supported"),
        ("Playback status", "Playing"),
        ("Network throughput", "12.3 Mbps"),
        ("Dropped frames", "2"),
        ("Missed frames", "20 (2.5%)"),
        ("Route", "Bale Direct"),
        ("Delivery", "Server Remux HLS"),
        ("Backend", "Bale Engine"),
        ("Video", "Media Foundation (FullySupported)"),
        ("Audio", "FFmpeg (AAC)"),
        ("Source", "mkv · hevc · 3840x2160"),
        ("Media bitrate", "19.0 Mbps"),
        ("Buffering", "3 times, 2.5 s"),
    }, Full().HudRows());

    [Fact]
    public void RowsWithoutAMeasuredValueAreLeftOut()
    {
        // Missed frames needs a frame rate (MissedFrames).
        var stats = new PlaybackStats
        {
            BackendRoute = "Native Direct",
            Smoothness = new PlaybackSmoothnessSnapshot(0, null, null, 0, 0, 0, 0, 0, 0, 0, 1, 1),
        };
        Assert.Equal([("Route", "Native Direct")], stats.HudRows());
        Assert.Empty(new PlaybackStats().HudRows());
    }

    [Fact]
    public void TheReasonAndTheWarningsAreALineEach()
    {
        var stats = new PlaybackStats { PlayMethod = "Direct play", Notes = ["container not supported", "audio converted"] };
        Assert.Equal([("Playback", "Direct play"), ("Diagnostics", "Container not supported"), ("Diagnostics", "Audio converted")], stats.HudRows());
    }

    [Theory]
    [InlineData(null, null)]
    [InlineData(1.0, null)]
    [InlineData(1.0004, null)]
    [InlineData(double.NaN, null)]
    [InlineData(0.0, null)]
    [InlineData(1.25, "1.25×")]
    [InlineData(0.5, "0.5×")]
    public void PlaybackRateRowAppearsOnlyWhileItIsNotOneTimesNormal(double? rate, string? expected)
    {
        var rows = new PlaybackStats { PlayMethod = "Direct play", PlaybackRate = rate }.HudRows();
        Assert.Equal(expected, rows.SingleOrDefault(row => row.Label == "Playback rate").Value);
    }

    [Theory]
    [InlineData(PlaybackStatsPhase.Loading, "Loading")]
    [InlineData(PlaybackStatsPhase.Playing, "Playing")]
    [InlineData(PlaybackStatsPhase.Paused, "Paused")]
    [InlineData(PlaybackStatsPhase.Seeking, "Seeking")]
    [InlineData(PlaybackStatsPhase.Rebuffering, "Rebuffering")]
    [InlineData(PlaybackStatsPhase.Ended, "Ended")]
    [InlineData(PlaybackStatsPhase.Error, "Error")]
    public void PhasesHaveAppleStatusNames(PlaybackStatsPhase phase, string expected) =>
        Assert.Equal([("Playback status", expected)], new PlaybackStats { Phase = phase }.HudRows());

    [Fact]
    public void PictureSizesUseTheMultiplicationSign() =>
        Assert.Equal("3840×2160", PlaybackStats.Dimensions(3840, 2160));
}
