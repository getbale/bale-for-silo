using System.Net;
using System.Text;
using System.Text.Json;
using Bale.Core.Playback;
using static Bale.Core.Tests.PlaybackTestSupport;

namespace Bale.Core.Tests;

/// <summary>
/// The reporter as C# asks it: each question's way to Rust and back. What it tells the server and when has its tests in Rust
/// (native/bale-core/src/player_session/tests/reports.rs).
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
        await reporter.StopAsync("session", 17.25, true);

        Assert.Equal(["DELETE /api/v2/playback/session"], handler.Requests);
        Assert.All(handler.Profiles, profile => Assert.Equal("profile", profile));
        Assert.StartsWith("""{"installation_id":"installation","is_paused":true,"position":17.25,"sequence":1,"stop_id":""", handler.Bodies[0]);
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
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => closed.StopAsync("session", 1, false));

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
