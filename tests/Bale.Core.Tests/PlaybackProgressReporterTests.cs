using System.Net;
using System.Text;
using System.Text.Json;
using Bale.Core.Playback;
using static Bale.Core.Tests.PlaybackTestSupport;

namespace Bale.Core.Tests;

/// <summary>
/// The reporter as C# asks it: each question's way to Rust and back. What it tells the server and when has its tests in Rust
/// (native/bale-core/src/player_session/tests/reports.rs), and is compared with the C# one in
/// <see cref="RustPortProgressDifferentialTests"/>.
/// </summary>
public sealed class PlaybackProgressReporterTests
{
    private const string Problems = "https://siloserver.org/docs/api/v2/problems/";

    [Fact]
    public async Task APlayIsToldFromItsStartToItsEnd()
    {
        var handler = new Handler();
        using var server = new HandlerServer(handler);
        using var client = Create(server);
        var reporter = client.Playback.CreateProgressReporter(new Installation(), null, "login");
        await reporter.AttachSessionAsync("session", 3, true);
        await reporter.RecordPositionAsync("session", 4, false);
        await reporter.ReportProgressAsync("session", 10, false);
        await reporter.StopAsync("session", 17.25, true);
        Assert.Equal(0, await reporter.ReplayAsync());

        Assert.Equal(["POST /api/v2/playback/session/progress", "DELETE /api/v2/playback/session"], handler.Requests);
        Assert.All(handler.Profiles, profile => Assert.Equal("profile", profile));
        Assert.Equal("""{"installation_id":"installation","is_paused":false,"position":10,"sequence":1}""", handler.Bodies[0]);
        Assert.StartsWith("""{"installation_id":"installation","is_paused":true,"position":17.25,"sequence":2,"stop_id":""", handler.Bodies[1]);
        var over = await Assert.ThrowsAsync<InvalidOperationException>(() => reporter.ReportProgressAsync("session", 20, false));
        Assert.Equal("Playback is stopping or no longer active.", over.Message);
    }

    /// <summary>Lost sessions get no stop, and nothing else afterwards.</summary>
    [Fact]
    public async Task ALostSessionIsForgottenInSilence()
    {
        var handler = new Handler();
        using var server = new HandlerServer(handler);
        using var client = Create(server);
        var reporter = client.Playback.CreateProgressReporter(new Installation(), null, "login");
        await reporter.AttachSessionAsync("session");
        await reporter.AbandonLostSessionAsync("session");
        await Assert.ThrowsAsync<InvalidOperationException>(() => reporter.RecordPositionAsync("session", 20, false));
        Assert.Equal(0, await reporter.ReplayAsync());
        Assert.Empty(handler.Requests);
    }

    /// <summary>
    /// The heartbeat's first report comes after ten seconds, so all of it is in one test: each way it ends, and that it goes on
    /// for a lost session unless the player renews it.
    /// </summary>
    [Fact]
    public async Task TheHeartbeatEndsWithTheServersReasonOrTheLoss()
    {
        var watched = System.Diagnostics.Stopwatch.StartNew();
        var ends = await Task.WhenAll(
            WatchAsync(410, "playback_session_ended", "admin"), WatchAsync(410, "playback_session_ended", "no_progress"),
            WatchAsync(410, "playback_session_ended", "something_new"), WatchAsync(410, "playback_session_paused_timeout", null),
            WatchAsync(404, "playback_session_not_found", null));
        Assert.Equal([PlaybackServerEnd.Administrator, PlaybackServerEnd.NoProgress, PlaybackServerEnd.Unspecified, PlaybackServerEnd.PausedTimeout, null],
            ends.Select(exit => exit.End));
        Assert.True(ends[^1].SessionLost);
        Assert.True(watched.Elapsed >= TimeSpan.FromSeconds(10), $"{watched.Elapsed}");

        static async Task<PlaybackHeartbeatExit> WatchAsync(int status, string code, string? reason)
        {
            var handler = new Handler
            {
                Answer = (_, _) => Json(status, JsonSerializer.Serialize(new { type = Problems + code, title = "Gone", status, reason })),
            };
            using var server = new HandlerServer(handler);
            using var client = Create(server);
            var reporter = client.Playback.CreateProgressReporter(new Installation(), null, "login");
            await reporter.AttachSessionAsync("session", 42, true);
            using var ended = new CancellationTokenSource(TimeSpan.FromSeconds(30));
            if (status == 410) return new(await reporter.RunAsync("session", ended.Token));

            using var left = new CancellationTokenSource();
            await reporter.AttachSessionAsync("not renewed");
            var goesOn = reporter.RunAsync("not renewed", left.Token);
            var exit = await reporter.RunUntilEndedOrLostAsync("session", ended.Token);
            // The other session's report was refused in the same way, right after.
            while (handler.Requests.Count < 2) await Task.Delay(20, ended.Token);
            await Task.Delay(200);
            Assert.False(goesOn.IsCompleted);
            left.Cancel();
            await Assert.ThrowsAnyAsync<OperationCanceledException>(() => goesOn);
            return exit;
        }
    }

    [Fact]
    public async Task SwitchingAwayAndBackStillFencesAnOldReporter()
    {
        var handler = new Handler();
        using var server = new HandlerServer(handler);
        using var client = Create(server);
        var reporter = client.Playback.CreateProgressReporter(new Installation(), null, "login");
        await reporter.AttachSessionAsync("session");
        client.UseProfile("other");
        client.UseProfile("profile");
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => reporter.ReportProgressAsync("session", 10, false));
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => reporter.StopAsync("session", 10, false));
        Assert.Empty(handler.Requests);
    }

    /// <summary>Leaving a film waits for its stop only so long. The next start of the app sends it.</summary>
    [Fact]
    public async Task ACancelledStopReturnsAtOnceAndStaysInTheJournal()
    {
        using var file = new JournalFile();
        var asked = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        var silence = new TaskCompletionSource<HttpResponseMessage>();
        var handler = new Handler
        {
            Later = _ =>
            {
                asked.TrySetResult();
                return silence.Task;
            },
        };
        using var server = new HandlerServer(handler);
        using var client = Create(server);
        var reporter = client.Playback.CreateProgressReporter(new Installation(), file.Path, "login");
        await reporter.AttachSessionAsync("session");
        using var deadline = new CancellationTokenSource();
        var stop = reporter.StopAsync("session", 60, true, deadline.Token);
        await asked.Task.WaitAsync(TimeSpan.FromSeconds(10));
        deadline.Cancel();
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => stop.WaitAsync(TimeSpan.FromSeconds(2)));

        var entry = await file.EntryAsync();
        Assert.Equal((60d, false), (entry.Stop!.Position!.Value, entry.Terminal));
        // Nor does the next question wait for that server.
        await reporter.AttachSessionAsync("next").WaitAsync(TimeSpan.FromSeconds(2));
        silence.SetResult(Json(200, "{}"));
    }

    [Theory]
    [InlineData(-1)]
    [InlineData(double.NaN)]
    [InlineData(double.PositiveInfinity)]
    public async Task InvalidPositionsNeverReachTheServer(double position)
    {
        var handler = new Handler();
        using var server = new HandlerServer(handler);
        using var client = Create(server);
        var reporter = client.Playback.CreateProgressReporter(new Installation(), null, "login");
        await reporter.AttachSessionAsync("session");
        await Assert.ThrowsAsync<ArgumentOutOfRangeException>(() => reporter.RecordPositionAsync("session", position, false));
        await Assert.ThrowsAsync<ArgumentOutOfRangeException>(() => reporter.ReportProgressAsync("session", position, false));
        await Assert.ThrowsAsync<ArgumentOutOfRangeException>(() => reporter.StopAsync("session", position, false));
        Assert.Empty(handler.Requests);
    }

    [Fact]
    public async Task AClosedReporterEndsWhatStillWaitsAndTakesNothingMore()
    {
        using var server = new HandlerServer(new Handler());
        var client = Create(server);
        var closed = client.Playback.CreateProgressReporter(new Installation(), null, "login");
        await closed.AttachSessionAsync("session");
        var heartbeat = closed.RunAsync("session", default);
        closed.Dispose();
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => heartbeat.WaitAsync(TimeSpan.FromSeconds(5)));
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => closed.RecordPositionAsync("session", 1, false));

        // The client takes its reporters with it.
        var open = client.Playback.CreateProgressReporter(new Installation(), null, "login");
        await open.AttachSessionAsync("session");
        heartbeat = open.RunAsync("session", default);
        client.Dispose();
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => heartbeat.WaitAsync(TimeSpan.FromSeconds(5)));
    }

    private static HttpResponseMessage Json(int status, string body) => new((HttpStatusCode)status)
    {
        Content = new StringContent(body, Encoding.UTF8, status >= 400 ? "application/problem+json" : "application/json"),
    };

    /// <summary>A server that agrees to everything unless it is told otherwise.</summary>
    private sealed class Handler : HttpMessageHandler
    {
        public List<string> Requests { get; } = [];
        public List<string> Profiles { get; } = [];
        public List<string> Bodies { get; } = [];
        public Func<HttpRequestMessage, JsonElement, HttpResponseMessage>? Answer { get; init; }
        public Func<HttpRequestMessage, Task<HttpResponseMessage>>? Later { get; init; }

        protected override async Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken cancellationToken)
        {
            var text = request.Content is null ? "{}" : await request.Content.ReadAsStringAsync(cancellationToken);
            Requests.Add($"{request.Method} {request.RequestUri!.AbsolutePath}");
            Profiles.Add(Assert.Single(request.Headers.GetValues("X-Profile-Id")));
            Bodies.Add(text);
            using var document = JsonDocument.Parse(text);
            var body = document.RootElement;
            if (Later is { } later) return await later(request);
            if (Answer is { } answer) return answer(request, body);
            if (request.Method == HttpMethod.Get) return Json(200, Capabilities);
            if (request.Method == HttpMethod.Delete)
                return Json(200, $$"""{"outcome":"stopped","stop_id":{{body.GetProperty("stop_id").GetRawText()}}}""");
            return Json(200, $$$"""
                {"outcome":"applied","accepted":{"sequence":{{{body.GetProperty("sequence").GetRawText()}}},
                "position":{{{body.GetProperty("position").GetRawText()}}},"is_paused":{{{body.GetProperty("is_paused").GetRawText()}}}}}
                """);
        }
    }
}
