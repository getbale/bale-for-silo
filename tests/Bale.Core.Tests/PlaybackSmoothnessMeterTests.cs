using System.Globalization;
using Bale.Core.Playback;

namespace Bale.Core.Tests;

/// <summary>How a film's smoothness is read and worded. Rust proves the counting (native/bale-core/src/recorded_scripts.rs).</summary>
public class PlaybackSmoothnessMeterTests
{
    private static readonly PlaybackSmoothnessSnapshot Film = new(0, 660, 11.0 / 41 * 100, 30, 11, 0.3667, 8, 2.9336, 2, 0.5, 41, 30);

    [Fact]
    public void ANewMeterHasCountedNothing()
    {
        var result = new PlaybackSmoothnessMeter().Read(103, 60);
        Assert.Equal((0UL, 0, 0L), (result.DroppedFrames, result.MissedFrames, result.Stalls));
        Assert.Equal("0 (0.0%)", result.MissedText);
    }

    [Fact]
    public void TheWordsAreTheSameInEveryLanguage()
    {
        var previous = CultureInfo.CurrentCulture;
        try
        {
            CultureInfo.CurrentCulture = CultureInfo.GetCultureInfo("de-DE");
            Assert.Equal("660 (26.8%)", Film.MissedText);
            Assert.Equal("41.0 s for 30.0 s of media", Film.PlaybackTimeText);
            Assert.Equal("30 · 11000 ms · longest 367 ms · last 10 s 8/2934 ms · network 2/500 ms · decoder 28/10500 ms", Film.StallsText);
        }
        finally { CultureInfo.CurrentCulture = previous; }
    }

    /// <summary>Without a known frame rate nobody can say how many frames a stall was.</summary>
    [Fact]
    public void MissedFramesOfAnUnknownRateAreUnavailable()
    {
        var result = new PlaybackSmoothnessMeter().Read(2, null);
        Assert.Null(result.MissedPercent);
        Assert.Equal("unavailable", result.MissedText);
        Assert.Equal("unavailable", (Film with { MissedFrames = null }).MissedText);
    }
}
