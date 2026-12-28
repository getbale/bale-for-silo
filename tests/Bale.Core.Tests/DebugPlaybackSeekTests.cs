using System.Globalization;
using Bale.Xbox.Services;

namespace Bale.Core.Tests;

public class DebugPlaybackSeekTests
{
    [Theory]
    [InlineData("0", null, 0, false)]
    [InlineData("12.5", "true", 12.5, true)]
    [InlineData("123", "false", 123, false)]
    public void ParsesAbsoluteSecondsAndOptionalPause(string seconds, string? pause, double expected, bool paused)
    {
        Assert.True(DebugPlaybackSeek.TryParse(seconds, pause, out var request));
        Assert.Equal(expected, request.Seconds);
        Assert.Equal(paused, request.Pause);
    }

    [Theory]
    [InlineData(null, null)]
    [InlineData("", null)]
    [InlineData("-1", null)]
    [InlineData("NaN", null)]
    [InlineData("Infinity", null)]
    [InlineData("1e9", null)]
    [InlineData("9999999999999999999999999999", null)]
    [InlineData(" 12", null)]
    [InlineData("12,5", null)]
    [InlineData("1", "pause")]
    [InlineData("1", "TRUE")]
    public void RejectsUnsafeOrAmbiguousInput(string? seconds, string? pause) =>
        Assert.False(DebugPlaybackSeek.TryParse(seconds, pause, out _));

    [Fact]
    public void UsesInvariantSecondsEvenWithADecimalCommaCulture()
    {
        var previous = CultureInfo.CurrentCulture;
        try
        {
            CultureInfo.CurrentCulture = CultureInfo.GetCultureInfo("fr-FR");
            Assert.True(DebugPlaybackSeek.TryParse("12.5", null, out var request));
            Assert.Equal(12.5, request.Seconds);
        }
        finally { CultureInfo.CurrentCulture = previous; }
    }
}
