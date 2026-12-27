using Bale.Core.Playback;

namespace Bale.Core.Tests;

public class PlaybackTransportFeedbackTests
{
    [Theory]
    [InlineData(0, false, "0:00")]
    [InlineData(9.99, false, "0:09")]
    [InlineData(61, false, "1:01")]
    [InlineData(3599, false, "59:59")]
    [InlineData(3600, false, "1:00:00")]
    [InlineData(3671, false, "1:01:11")]
    [InlineData(61, true, "0:01:01")]
    [InlineData(double.NaN, false, "0:00")]
    [InlineData(double.PositiveInfinity, false, "0:00")]
    [InlineData(-1, false, "0:00")]
    public void AClockHasHoursOnceThereAreAnyOrWhenAsked(double seconds, bool forceHours, string expected) =>
        Assert.Equal(expected, PlaybackTransportFeedback.Clock(seconds, forceHours));
}
