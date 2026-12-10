using System.Net;
using System.Text;
using System.Text.Json;
using Bale.Core.Api.Models;
using Bale.Core.Detail;
using Bale.Core.Playback;
using static Bale.Core.Tests.PlaybackTestSupport;

namespace Bale.Core.Tests;

/// <summary>
/// A session the server lost (silo-server 60ee5122; Android 64b73d366 PlaybackSessionLifecycle.kt): progress and replans
/// answer 404 playback_session_not_found (or not_found) and the player renews from the current position, once.
/// </summary>
public class PlaybackSessionLossTests
{
    private const string Origin = "https://siloserver.org/docs/api/v2/problems/";
    private const string NotFound = """
        {"type":"https://siloserver.org/docs/api/v2/problems/playback_session_not_found",
         "title":"Playback session not found","status":404}
        """;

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
        Assert.Equal(PlaybackSessionLossAction.Confirm, PlaybackSessionLoss.DecideMedia(404));
        Assert.Equal(PlaybackSessionLossAction.Confirm, PlaybackSessionLoss.DecideMedia(410));
        Assert.Equal(PlaybackSessionLossAction.None, PlaybackSessionLoss.DecideMedia(403));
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

    [Fact]
    public async Task TheHeartbeatReturnsOnALostSessionAndTheJournalSettlesWithoutAStop()
    {
        var progress = 0;
        var stops = 0;
        var handler = new Handler(request => request.RequestUri!.AbsolutePath switch
        {
            "/api/v2/playback/session/progress" => ++progress == 1
                ? Json(HttpStatusCode.NotFound, """{"title":"Not Found","status":404}""")
                : Json(HttpStatusCode.NotFound, NotFound),
            "/api/v2/playback/session" => Count(ref stops),
            _ => Json(HttpStatusCode.OK, Capabilities),
        });
        using var client = Create(handler);
        var journal = new InMemoryPlaybackJournal();
        var reporter = client.Playback.CreateProgressReporter(new Installation(), journal, "login", new ImmediateClock());
        await reporter.AttachSessionAsync("session", 42, true);

        using var timeout = new CancellationTokenSource(TimeSpan.FromSeconds(30));
        var exit = await reporter.RunUntilEndedOrLostAsync("session", timeout.Token);
        Assert.True(exit.SessionLost);
        // The proxy's empty-code 404 kept the heartbeat going.
        Assert.Equal(2, progress);
        Assert.True(PlaybackSessionLoss.IsLost(reporter.LastProgressError));

        await reporter.AbandonLostSessionAsync("session");
        Assert.True(Assert.Single(await journal.ReadAsync()).Terminal);
        Assert.Equal(0, await reporter.ReplayAsync());
        await Assert.ThrowsAsync<InvalidOperationException>(() => reporter.ReportProgressAsync("session", 50, true));
        Assert.Equal(0, stops);
    }

    [Fact]
    public async Task TheOldHeartbeatKeepsGoingOnALostSession()
    {
        var sent = 0;
        var handler = new Handler(request => request.Method == HttpMethod.Get ? Json(HttpStatusCode.OK, Capabilities)
            : ++sent < 3 ? Json(HttpStatusCode.NotFound, NotFound)
            : Json(HttpStatusCode.Gone, """{"type":"https://siloserver.org/docs/api/v2/problems/playback_session_ended","status":410}"""));
        using var client = Create(handler);
        var reporter = client.Playback.CreateProgressReporter(new Installation(), new InMemoryPlaybackJournal(), "login",
            new ImmediateClock());
        await reporter.AttachSessionAsync("session");
        using var timeout = new CancellationTokenSource(TimeSpan.FromSeconds(30));
        Assert.Equal(PlaybackServerEnd.Administrator, await reporter.RunAsync("session", timeout.Token));
        Assert.Equal(3, sent);
    }

    private static HttpResponseMessage Count(ref int count)
    {
        count++;
        return Json(HttpStatusCode.OK, """{"outcome":"stopped","stop_id":"stop"}""");
    }

    private static HttpResponseMessage Json(HttpStatusCode status, string body) => new(status)
    {
        Content = new StringContent(body, Encoding.UTF8, (int)status >= 400 ? "application/problem+json" : "application/json"),
    };

    private sealed class Handler(Func<HttpRequestMessage, HttpResponseMessage> answer) : HttpMessageHandler
    {
        protected override async Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken cancellationToken)
        {
            if (request.Content is not null) JsonDocument.Parse(await request.Content.ReadAsStringAsync(cancellationToken)).Dispose();
            return answer(request);
        }
    }

    private sealed class ManualClock : TimeProvider
    {
        private long _ticks;
        public override long TimestampFrequency => TimeSpan.TicksPerSecond;
        public override long GetTimestamp() => _ticks;
        public void Advance(TimeSpan by) => _ticks += by.Ticks;
    }

    private sealed class ImmediateClock : TimeProvider
    {
        private long _ticks;
        public override long TimestampFrequency => TimeSpan.TicksPerSecond;
        public override long GetTimestamp() => Interlocked.Read(ref _ticks);
        public override DateTimeOffset GetUtcNow() => DateTimeOffset.UnixEpoch + TimeSpan.FromTicks(GetTimestamp());

        public override ITimer CreateTimer(TimerCallback callback, object? state, TimeSpan dueTime, TimeSpan period)
        {
            Interlocked.Add(ref _ticks, Math.Max(0, dueTime.Ticks));
            ThreadPool.QueueUserWorkItem(_ => callback(state));
            return new Timer();
        }

        private sealed class Timer : ITimer
        {
            public bool Change(TimeSpan dueTime, TimeSpan period) => true;
            public void Dispose() { }
            public ValueTask DisposeAsync() => default;
        }
    }
}
