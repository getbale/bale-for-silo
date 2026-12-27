using Bale.Core.Api.Models;
using Bale.Core.Detail;
using Bale.Core.Playback;

namespace Bale.Core.Tests;

/// <summary>
/// A session the server lost (silo-server 60ee5122; Android 64b73d366 PlaybackSessionLifecycle.kt): progress and replans
/// answer 404 playback_session_not_found (or not_found) and the player renews from the current position, once.
/// </summary>
public class PlaybackSessionLossTests
{
    /// <summary>
    /// Which answers mean what: native/bale-core/src/player_session/tests/ended.rs, and PlayerCallsTests against the old rule.
    /// </summary>
    [Theory]
    [InlineData("lost", true)]
    [InlineData("administrator", false)]
    [InlineData("paused_timeout", false)]
    [InlineData(null, false)]
    public void OnlyALostSessionIsRenewed(string? over, bool lost)
    {
        var error = new Problem { ResponseStatusCode = 404, SessionOver = over };
        Assert.Equal(lost, PlaybackSessionLoss.IsLost(error));
        // The server's own ends leave with their notice; they are never renewed.
        Assert.Equal(over is not null && !lost, PlaybackServerEnds.From(error) is not null);
    }

    [Fact]
    public void AnotherFailureIsNoLostSession()
    {
        Assert.False(PlaybackSessionLoss.IsLost(new HttpRequestException("offline")));
        Assert.False(PlaybackSessionLoss.IsLost(null));
    }

    [Fact]
    public void TheRenewalKeepsThePlayingFileEditionAndTracks()
    {
        var original = new PlaybackSelection(null, null, null, "edition");
        Assert.Equal(new PlaybackSelection("file", 2, 3, "edition"), PlaybackSessionLoss.RenewalSelection(original, "file", 2, 3));
        // No subtitle in the plan means Off; no audio keeps the original choice.
        Assert.Equal(new PlaybackSelection("file", null, -1, "edition"), PlaybackSessionLoss.RenewalSelection(original, "file", null, null));
        Assert.Equal(new PlaybackSelection("picked", 1, -1, null),
            PlaybackSessionLoss.RenewalSelection(new PlaybackSelection("picked", 1, 4), null, null, null));
    }

    [Fact]
    public void TheGateRenewsOncePerLossNotInALoop()
    {
        var time = new ManualClock();
        var gate = new PlaybackSessionRenewalGate(time);
        Assert.True(gate.TryRenew());
        time.Advance(TimeSpan.FromSeconds(30));
        Assert.False(gate.TryRenew());
        time.Advance(PlaybackSessionRenewalGate.QuietPeriod);
        Assert.True(gate.TryRenew());
        Assert.False(gate.TryRenew());
        gate.Reset();
        Assert.True(gate.TryRenew());
    }

    private sealed class ManualClock : TimeProvider
    {
        private long _ticks;
        public override long TimestampFrequency => TimeSpan.TicksPerSecond;
        public override long GetTimestamp() => _ticks;
        public void Advance(TimeSpan by) => _ticks += by.Ticks;
    }
}
