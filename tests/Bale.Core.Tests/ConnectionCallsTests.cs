using Bale.Core.Playback;
using Bale.Core.Settings;

namespace Bale.Core.Tests;

/// <summary>
/// The calls of native/bale-core/src/playback_calls/connection.rs against the requests that C# made before: the same requests and
/// results, and the same known of the connection afterwards, whatever the server answers.
/// </summary>
public sealed class ConnectionCallsTests
{
    private const string Connection = "/api/v2/playback/connection";
    private const string Probe = "/probe";

    /// <summary>Fits every call, a renewed login's included, and is a problem document as well.</summary>
    private const string Document = """
        {"type":"about:blank","title":"Not found","detail":"No such reading","status":404,
         "access_token":"new-at","refresh_token":"new-rt","expires_in":3600,
         "allowed":true,"state":"available","features":["connection_speed_v1","buffering_quality_v1"],"bandwidth_probe_url":"/probe?key=a",
         "bandwidth_probe_automatic":false,"bandwidth_probe_target_kbps":25000,"bandwidth_probe_max_age_seconds":60,
         "connection":"c","probe":{"kbps":48000,"lower_bound":true,"measured_at":"2026-12-23T11:00:00Z","transport":"wifi"},
         "playback_sample":{"kbps":50000,"measured_at":"2026-12-23T11:30:00Z"},
         "learned_limit":{"kbps":8000,"observed_at":"2026-12-23T11:30:00Z","expires_at":null},"auto_budget_kbps":38400}
        """;

    /// <summary>Known before each call. A failure keeps it, and a reset forgets its limit.</summary>
    private static readonly ConnectionStateV2 Earlier = new()
    {
        Connection = "earlier", LearnedLimit = new(9_000, SessionComparison.Now, null), AutoBudgetKbps = 7_200,
    };

    /// <summary>Each call, where it goes, and whether it asks a busy server again.</summary>
    private static readonly Dictionary<string, (string Path, bool Repeats, Func<IPlayerCalls, Task<object?>> Run)> Calls = new()
    {
        ["playback.connection"] = (Connection, true, async player => await player.ConnectionAsync()),
        ["playback.speed_test"] = (Probe, false, player => MeasureAsync(player, ConnectionSpeedTestMode.Quick, 25_000)),
        ["playback.speed_test for Settings"] = (Probe, false, player => MeasureAsync(player, ConnectionSpeedTestMode.Accurate, 25_000)),
        ["playback.speed_report"] = ("/api/v2/playback/bandwidth-probe/results", true,
            async player => await player.ReportSpeedAsync(new(48_000, 30_000_000, 5_000, "ethernet", false, true))),
        ["playback.reset_limit"] = ("/api/v2/playback/connection/learned-limit", true, async player => await player.ResetLimitAsync()),
        ["playback.route_event"] = ("/api/v2/playback/route-events", false, async player => await player.ReportRouteAsync(
            new("adoption", 125_000, 2, 9_000, 6_000, 63_000, BufferingQualityMode.Always, BufferingAction.Lowered, 44_100) { ThroughputKbps = 30_000 },
            PlaybackTestSupport.Start(), "s/1 é", new() { PlanId = "plan \"1\"", PlanAttemptKey = "key", AppliedQuirks = [new() { Id = "q" }] })),
    };

    public static TheoryData<string> CallNames => new(Calls.Keys);

    /// <summary>What a test came to, but for its figures: no two downloads take the same time.</summary>
    private static async Task<object?> MeasureAsync(IPlayerCalls player, ConnectionSpeedTestMode mode, int? targetKbps, string probe = Probe + "?key=a&size=5")
    {
        var outcome = await player.SpeedTestAsync(probe, mode, targetKbps);
        return (outcome.Result is not null, outcome.RetryAfter, outcome.WindowKbps.Count > 0);
    }

    /// <summary>All but the server's port.</summary>
    private static string Known(ConnectionSpeedState speed) => SessionComparison.Text((speed.Connection, speed.HeldUntil,
        speed.Schedule is { } schedule ? $"{schedule.ProbeUrl.PathAndQuery} {schedule.TargetKbps} {schedule.Automatic} {schedule.MaxAge}" : null));

    /// <summary>Compares the two, with what they know of the connection afterwards, and says for which answer they differ.</summary>
    /// <param name="answer">Also gets the client, for what happens to it while the server thinks.</param>
    private static async Task<SessionOutcome> SameAsync(object about, Func<LoopbackApiRequest, ISessionClient, LoopbackApiAnswer?> answer,
        Func<IPlayerCalls, Task<object?>> run)
    {
        var known = new List<string>();
        try
        {
            var outcome = await SessionComparison.SameAsync(answer, async client =>
            {
                var player = client.Player;
                player.Speed.Update(null, Earlier);
                try
                {
                    return await run(player);
                }
                finally
                {
                    known.Add(Known(player.Speed));
                }
            });
            Assert.Equal(known[0], known[1]);
            return outcome;
        }
        catch (Exception error)
        {
            throw new Xunit.Sdk.XunitException($"With {about}: {error.Message}", error);
        }
    }

    private static Task<SessionOutcome> SameAsync(object about, Func<LoopbackApiRequest, LoopbackApiAnswer?> answer, Func<IPlayerCalls, Task<object?>> run) =>
        SameAsync(about, (request, _) => answer(request), run);

    [Theory]
    [MemberData(nameof(CallNames))]
    public async Task EveryAnswerIsTakenAsBefore(string name)
    {
        var (path, repeats, run) = Calls[name];
        var answers = SessionComparison.Answers(Document);
        // A server that stays busy: AServerThatStaysBusyRefusesNow. One that is busy and doesn't say for how long is only asked once here.
        answers = repeats ? answers.Where(answer => answer.Status is not (429 or 503 or 504)) : answers.Append(new(429, Document)).Append(new(503, Document));
        foreach (var answer in answers) await SameAsync(answer, request => request.Path == path ? answer : Document, run);
    }

    /// <summary>
    /// The generated client's request layer had a failure of its own for a server that stays busy, and nobody handled it. Now that is a
    /// refusal like any other: no state, a result that was not delivered, a limit that is still there.
    /// </summary>
    [Theory]
    [InlineData(429, ConnectionSpeedReport.Refused)]
    [InlineData(503, ConnectionSpeedReport.TransportFailure)]
    [InlineData(504, ConnectionSpeedReport.TransportFailure)]
    public async Task AServerThatStaysBusyRefusesNow(int status, ConnectionSpeedReport report)
    {
        var results = new Dictionary<string, object?> { ["playback.connection"] = null, ["playback.speed_report"] = report, ["playback.reset_limit"] = false };
        foreach (var (name, (path, _, run)) in Calls.Where(call => call.Value.Repeats))
        {
            foreach (var before in new[] { true, false })
            {
                using var server = LoopbackApiServer.Of(request => Task.FromResult<LoopbackApiAnswer?>(
                    request.Path == path ? new LoopbackApiAnswer(status, Document) { Headers = [("Retry-After", "0")] } : Document));
                using var client = SessionComparison.SignedIn(before, server.Uri);
                client.Player.Speed.Update(null, Earlier);

                object? result = null;
                var error = await Record.ExceptionAsync(async () => result = await run(client.Player));

                if (before) Assert.IsType<AggregateException>(error);
                else Assert.Null(error);
                if (!before) Assert.Equal(results[name], result);
                Assert.Equal(4, server.Requests.Count(request => request.Path == path));
                Assert.Same(Earlier, client.Player.Speed.Connection);
            }
        }
    }

    [Theory]
    [MemberData(nameof(CallNames))]
    public Task ARedirectIsTakenAsBefore(string name)
    {
        var (path, _, run) = Calls[name];
        return PlayerCallsTests.SameWhenRedirectedAsync(path, Document, (about, answer) => SameAsync(about, answer, run));
    }

    [Theory]
    [MemberData(nameof(CallNames))]
    public async Task ALostConnectionIsTakenAsBefore(string name)
    {
        var (path, _, run) = Calls[name];
        var outcome = await SameAsync(name, request => request.Path == path ? LoopbackApiAnswer.Lost : Document, run);
        // The request layer sends what is safe to repeat once more.
        var sent = outcome.Requests.Where(request => request.Path == path).ToArray();
        Assert.Equal(sent[0].Method == "POST" ? 1 : 2, sent.Length);
    }

    [Theory]
    [MemberData(nameof(CallNames))]
    public async Task AnAnswerForAnotherViewerIsTakenAsBefore(string name)
    {
        var (path, _, run) = Calls[name];
        LoopbackApiAnswer[] answers = [Document, new(401, Document), new(410, Document), new(500, "<html>", "text/html")];
        foreach (var answer in answers)
        {
            await SameAsync(answer, (request, client) =>
            {
                if (request.Path != path) return Document;
                client.UseProfile("other");
                return answer;
            }, run);
        }
    }

    [Theory]
    [MemberData(nameof(CallNames))]
    public async Task ARejectedLoginIsRenewedAsBefore(string name)
    {
        var (path, _, run) = Calls[name];
        var renewed = await SameAsync(name, request => request.Path == path && request.Bearer == "old-at" ? new LoopbackApiAnswer(401, Document) : Document, run);
        Assert.Null(renewed.Error);
        Assert.Equal(2, renewed.Requests.Count(request => request.Path == path));

        // A session that ended is no refusal of this call: it still ends in its own failure.
        var ended = await SameAsync(name, request => request.Path == path || request.Path.EndsWith("/auth/refresh", StringComparison.Ordinal)
            ? new LoopbackApiAnswer(401, Document) : Document, run);
        Assert.IsAssignableFrom<ApiException>(ended.Error);
        Assert.Equal(["expired"], ended.Events);
    }

    [Theory]
    [InlineData("7")]
    [InlineData(" 7 ")]
    [InlineData("0")]
    [InlineData("-1")]
    [InlineData("1.5")]
    [InlineData("soon")]
    [InlineData("")]
    [InlineData("2147483647")]
    [InlineData("2147483648")]
    [InlineData("99999999999999999999")]
    [InlineData("Sun, 06 Nov 1994 08:49:37 GMT")]
    public Task ABusyServerSaysHowLongToWaitAsBefore(string wait) => SameAsync(wait, request => request.Path == Probe
        ? new LoopbackApiAnswer(429, Document) { Headers = [("Retry-After", wait)] } : Document, Calls["playback.speed_test"].Run);

    [Fact]
    public async Task ABusyServerMaySayUntilWhen()
    {
        var until = DateTimeOffset.UtcNow.AddMinutes(10);
        using var server = LoopbackApiServer.Of(_ => Task.FromResult<LoopbackApiAnswer?>(new(429, "") { Headers = [("Retry-After", until.ToString("R"))] }));
        foreach (var before in new[] { true, false })
        {
            using var client = SessionComparison.SignedIn(before, server.Uri);
            var outcome = await client.Player.SpeedTestAsync(Probe, ConnectionSpeedTestMode.Quick, null);
            Assert.InRange(outcome.RetryAfter!.Value, TimeSpan.FromMinutes(9), TimeSpan.FromMinutes(10));
        }
    }

    [Theory]
    [InlineData("/probe")]
    [InlineData("/probe?size=1")]
    [InlineData("/probe?a=1&size=2&b=é&size=3&sizes=4")]
    [InlineData("/pro%20be/é?token=a%2Fb+c%3D")]
    public async Task ATestAsksForItsBytesAsBefore(string probe)
    {
        foreach (var (mode, size) in new[] { (ConnectionSpeedTestMode.Quick, "100000000"), (ConnectionSpeedTestMode.Accurate, "1000000000") })
        {
            foreach (var target in new int?[] { null, 25_000 })
            {
                var outcome = await SameAsync(probe, _ => Document, player => MeasureAsync(player, mode, target, probe));
                Assert.Equal(size, Assert.Single(outcome.Requests).Query["size"]);
            }
        }
    }

    [Fact]
    public async Task AStateIsReadAsBefore()
    {
        var states = 0;
        foreach (var state in new[]
        {
            Document, "\uFEFF" + Document, "{}", "null", "[]", "7", "\"text\"", """{"connection":7}""", """{"auto_budget_kbps":1.5}""", """{"auto_budget_kbps":1e3}""",
            """{"auto_budget_kbps":"7"}""", """{"auto_budget_kbps":null,"unknown":{"deep":[1]}}""", """{"probe":{}}""", """{"probe":{"kbps":7}}""",
            """{"probe":{"kbps":7,"lower_bound":false,"measured_at":"2026-12-23T11:00:00+02:00"}}""", """{"probe":{"kbps":7,"lower_bound":0,"measured_at":"x"}}""",
            """{"learned_limit":{"kbps":7,"observed_at":"2026-12-23T11:00:00.123456789Z"}}""", """{"connection":"a","connection":"b"}""", "{} {}", "{,}",
        })
        {
            var outcome = await SameAsync(state, request => request.Path == Connection ? state : Document, Calls["playback.connection"].Run);
            if (outcome.Error is null) states++;
        }
        Assert.InRange(states, 5, 15);
    }

    /// <summary>A server without speed tests, or whose probe is elsewhere, isn't asked for its state.</summary>
    [Theory]
    [InlineData("connection_speed_v1", "x")]
    [InlineData("buffering_quality_v1", "x")]
    [InlineData("/probe?key=a", "")]
    [InlineData("/probe?key=a", "https://elsewhere.example/probe")]
    [InlineData("/probe?key=a", "//elsewhere.example/probe")]
    public async Task WithoutAnOfferNothingIsAskedAsBefore(string offered, string instead)
    {
        var outcome = await SameAsync(instead, _ => Document.Replace(offered, instead, StringComparison.Ordinal), Calls["playback.connection"].Run);
        Assert.Equal("/api/v2/playback/capabilities", Assert.Single(outcome.Requests).Path);
        Assert.Equal("null", outcome.Result);
    }
}
