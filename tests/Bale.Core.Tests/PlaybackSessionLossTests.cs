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
    private const string Origin = "https://siloserver.org/docs/api/v2/problems/";

    private static Problem Problem(int status, string? code) => new()
    {
        ResponseStatusCode = status, Type = code is null ? null! : Origin + code,
    };

    [Fact]
    public void OnlyA404WithASessionCodeIsALostSession()
    {
        Assert.True(PlaybackSessionLoss.IsLost(Problem(404, "playback_session_not_found")));
        Assert.True(PlaybackSessionLoss.IsLost(Problem(404, "not_found")));
        // A proxy's empty-code 404, another code or another status are not.
        Assert.False(PlaybackSessionLoss.IsLost(Problem(404, null)));
        Assert.False(PlaybackSessionLoss.IsLost(new Problem { ResponseStatusCode = 404, Type = "playback_session_not_found" }));
        Assert.False(PlaybackSessionLoss.IsLost(Problem(404, "unsupported_source")));
        Assert.False(PlaybackSessionLoss.IsLost(Problem(410, "playback_session_not_found")));
        Assert.False(PlaybackSessionLoss.IsLost(new HttpRequestException("offline")));
        Assert.False(PlaybackSessionLoss.IsLost(null));
    }

    [Fact]
    public void ProgressAndReplansRenewButMediaFailuresOnlyAskForConfirmation()
    {
        foreach (var source in new[] { PlaybackSessionLossSource.Progress, PlaybackSessionLossSource.Replan })
        {
            Assert.Equal(PlaybackSessionLossAction.Renew, PlaybackSessionLoss.Decide(source, Problem(404, "playback_session_not_found")));
            Assert.Equal(PlaybackSessionLossAction.None, PlaybackSessionLoss.Decide(source, Problem(404, null)));
            // The server's own ends leave with their notice; they are never renewed.
            Assert.Equal(PlaybackSessionLossAction.None, PlaybackSessionLoss.Decide(source, Problem(410, "playback_session_ended")));
            Assert.Equal(PlaybackSessionLossAction.None, PlaybackSessionLoss.Decide(source, Problem(410, "playback_session_paused_timeout")));
        }
        Assert.Equal(PlaybackSessionLossAction.Confirm,
            PlaybackSessionLoss.Decide(PlaybackSessionLossSource.Media, Problem(404, "playback_session_not_found")));
        Assert.Equal(PlaybackSessionLossAction.Confirm, PlaybackSessionLoss.Decide(PlaybackSessionLossSource.Media, Problem(404, null)));
        Assert.Equal(PlaybackSessionLossAction.Confirm, PlaybackSessionLoss.Decide(PlaybackSessionLossSource.Media, Problem(410, null)));
        Assert.Equal(PlaybackSessionLossAction.None,
            PlaybackSessionLoss.Decide(PlaybackSessionLossSource.Media, Problem(410, "playback_session_ended")));
        Assert.Equal(PlaybackSessionLossAction.None, PlaybackSessionLoss.Decide(PlaybackSessionLossSource.Media, Problem(503, null)));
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
