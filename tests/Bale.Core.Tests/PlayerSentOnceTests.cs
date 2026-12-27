using Bale.Core.Detail;
using Bale.Core.Playback;

namespace Bale.Core.Tests;

/// <summary>
/// A start, a replan and a stop reach the server once. Neither a busy server, a rejected login nor a connection that is lost
/// after the request makes Bale send one again: only the player knows whether it still wants it.
/// </summary>
public sealed class PlayerSentOnceTests
{
    private static readonly PlaybackStartRequestV3 Start = PlaybackStartBuilder.Build("file", "viewer", "attempt-id", 0,
        PlaybackSelection.Auto, ConsoleEvidence.Default, SessionComparison.Identity);

    private static readonly Dictionary<string, (string Path, Func<IPlayerCalls, Task<object?>> Run)> Calls = new()
    {
        ["start"] = ("/api/v2/playback/start", player => player.StartAsync(Start)),
        ["replan"] = ("/api/v2/playback/s/replan", player => player.ReplanAsync("s",
            PlaybackReplan.ForSeek(Start, new() { PlanId = "plan", PlanAttemptKey = "key" }, "plan-attempt", [], 1, 60))),
        ["stop"] = ("/api/v2/playback/s", player => player.StopAsync("s", new("installation", "stop", 1, 60, false))),
    };

    public static TheoryData<string> CallNames => new(Calls.Keys);

    /// <summary>The refusals a client may answer by asking again, at once.</summary>
    private static readonly LoopbackApiAnswer[] Failures =
        [.. new[] { 429, 502, 503, 504 }.Select(status => new LoopbackApiAnswer(status, "{}") { Headers = [("Retry-After", "0")] }), LoopbackApiAnswer.Lost];

    private static void AssertIsFailure(LoopbackApiAnswer answer, Exception? error)
    {
        if (answer == LoopbackApiAnswer.Lost) Assert.IsType<HttpRequestException>(error);
        else Assert.Equal(answer.Status, Assert.IsAssignableFrom<ApiException>(error).ResponseStatusCode);
    }

    private static LoopbackApiServer Server(string path, LoopbackApiAnswer answer) => LoopbackApiServer.Of(request =>
        Task.FromResult<LoopbackApiAnswer?>(request.Path == path ? answer : PlaybackTestSupport.Capabilities));

    [Theory]
    [MemberData(nameof(CallNames))]
    public async Task WhateverBecomesOfItItIsSentOnce(string name)
    {
        var (path, run) = Calls[name];
        LoopbackApiAnswer[] failures = [.. Failures, new(429, "{}"), new(503, "{}"), new(500, "{}"), new(401, "{}"), new(410, "{}")];
        // On a connection that was used before, a lost answer may only mean that the server had closed it meanwhile. Other
        // requests are sent again then.
        foreach (var used in new[] { false, true })
        {
            foreach (var failure in failures)
            {
                using var server = Server(path, failure);
                using var client = SessionComparison.SignedIn(false, server.Uri);
                var login = SessionComparison.Text(client.Login);
                if (used) await client.Player.CapabilitiesAsync();

                var error = await Record.ExceptionAsync(() => run(client.Player).WaitAsync(TimeSpan.FromSeconds(30)));

                AssertIsFailure(failure, error);
                Assert.Single(server.Requests, request => request.Path == path);
                // A rejected login is the answer: it isn't renewed for this.
                Assert.All(server.Requests, request => Assert.True(request.Path == path || request.Path == "/api/v2/playback/capabilities", request.Path));
                Assert.Equal(login, SessionComparison.Text(client.Login));
            }
        }
    }

    /// <summary>What the request layer did to a stop before: a connection lost after it made it send the stop again.</summary>
    [Fact]
    public async Task ALostStopWasSentTwiceBefore()
    {
        var (path, run) = Calls["stop"];
        foreach (var before in new[] { true, false })
        {
            using var server = Server(path, LoopbackApiAnswer.Lost);
            using var client = SessionComparison.SignedIn(before, server.Uri);
            await Assert.ThrowsAsync<HttpRequestException>(() => run(client.Player));
            Assert.Equal(before ? 2 : 1, server.Requests.Length);
        }
    }
}
