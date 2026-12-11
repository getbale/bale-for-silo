using Bale.Core.Playback;

namespace Bale.Core.Tests;

public class FrozenClockTests
{
    [Fact]
    public void AClockThatStandsStillForASecondIsWaiting()
    {
        var clock = new FrozenClock();
        Assert.False(clock.Observe(78.2, 100, true, 0));
        Assert.False(clock.Observe(78.2, 100, true, 900));
        Assert.True(clock.Observe(78.2, 100, true, 1_000));
        Assert.True(clock.Observe(78.2, 100, true, 90_000));
        Assert.False(clock.Observe(78.3, 100, true, 90_100));
        Assert.False(clock.Observe(78.3, 100, true, 90_900));
    }

    [Fact]
    public void APauseOrSeekStartsOverAndTheEndIsNotAWait()
    {
        var clock = new FrozenClock();
        clock.Observe(10, 100, true, 0);
        Assert.False(clock.Observe(10, 100, false, 5_000));
        Assert.False(clock.Observe(10, 100, true, 5_500));
        Assert.True(clock.Observe(10, 100, true, 6_000));
        clock.Observe(99.5, 100, true, 7_000);
        Assert.False(clock.Observe(99.5, 100, true, 20_000));
        // An unknown duration has no end to wait for.
        clock.Observe(5, double.NaN, true, 30_000);
        Assert.True(clock.Observe(5, double.NaN, true, 31_000));
    }
}
