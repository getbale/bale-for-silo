using System.Text.Json.Nodes;
using Bale.Core.Api.Models;
using Bale.Core.Detail;
using Bale.Core.Playback;

namespace Bale.Core.Tests;

/// <summary>
/// The calls of native/bale-core/src/playback_calls.rs that make a play against the generated client they replaced: the same
/// requests, the same answers and failures, and the same made of them, whatever the server answers.
/// </summary>
public sealed class PlayerCallsTests
{
    private const string Origin = "https://siloserver.org/docs/api/v2/problems/";
    /// <summary>Part of every token, address and grant, so that nothing a failure says may contain it.</summary>
    private const string Secret = "s3cret";
    private const string Session = "s/1 é";
    private const string Play = "/api/v2/playback/s%2F1%20%C3%A9";
    private const string Capabilities = "/api/v2/playback/capabilities";

    /// <summary>Fits every call, a renewed login's included, and is a problem document as well.</summary>
    private static readonly string Document = WithDecision($$"""
        {"type":"{{Origin}}{{PlaybackSessionLoss.NotFoundCode}}","title":"Not found","detail":"No such session","status":404,"instance":"/x",
         "errors":[{"location":"body.position","code":"out_of_range","message":"Too far","value":5},{"location":"body.sequence"}],
         "access_token":"new-at","refresh_token":"new-rt","expires_in":3600,
         "allowed":true,"state":"available","protocol_versions":[2,3],"features":["sequenced_progress_v1"],"installation_id":"installation",
         "deliveries":["hls"],"revision":"1","bandwidth_probe_url":"/probe","bandwidth_probe_automatic":true,"bandwidth_probe_target_kbps":100000,
         "bandwidth_probe_max_age_seconds":60,"stop_id":"stop","accepted":{"sequence":7,"position":12.25,"is_paused":true},"history_id":"h",
         "file_id":"7","intro":{"start_seconds":1,"end_seconds":9.5},"marker_segments":[{"kind":"credits","start_seconds":80,"end_seconds":95.5}]}
        """);

    private static readonly PlaybackStartRequestV3 Start = PlaybackStartBuilder.Build("file", "viewer", "attempt-id", 12.5,
        new PlaybackSelection(AudioIndex: 1), ConsoleEvidence.Default, SessionComparison.Identity);

    private static readonly PlaybackReplanRequestV3 Replan = PlaybackReplan.ForSeek(Start, new()
    {
        PlanId = "plan", PlanAttemptKey = "key", SelectedTracks = new() { Audio = new() { Id = "é \"1\"", Index = 1 } },
    }, "plan-attempt", ["earlier"], 1, 1234.5);

    /// <summary>Each call, and where it goes.</summary>
    private static readonly Dictionary<string, (string Method, string Path, Func<IPlayerCalls, Task<object?>> Run)> Calls = new()
    {
        ["playback.capabilities"] = ("GET", Capabilities, player => player.CapabilitiesAsync()),
        ["playback.start"] = ("POST", "/api/v2/playback/start", player => player.StartAsync(Start)),
        ["playback.replan"] = ("POST", Play + "/replan", player => player.ReplanAsync(Session, Replan)),
        ["playback.progress"] = ("POST", Play + "/progress", player => player.ProgressAsync(Session, new("installation é", 7, 12.25, true))),
        ["playback.stop"] = ("DELETE", Play, player => player.StopAsync(Session, new("installation", "stop \"<é>\"", long.MaxValue, 1e-7, false))),
        // What the journal has when the play never reported anything.
        ["playback.stop of a play without a report"] = ("DELETE", Play, player => player.StopAsync(Session, new("installation", "stop"))),
        ["playback.markers"] = ("GET", "/api/v2/markers/files/7%2F1%20%C3%A9", async player => Ranges(await player.MarkersAsync("7/1 é"))),
    };

    private static MarkerRange[][] Ranges(MarkerTimeline markers) => Enum.GetValues<MarkerKind>().Select(kind => markers.Ranges(kind).ToArray()).ToArray();

    public static TheoryData<string> CallNames => new(Calls.Keys);

    private static string WithDecision(string members)
    {
        var document = JsonNode.Parse(new CatalogAnswerGenerator(new Random(5)).Decision(whole: true))!.AsObject();
        foreach (var (name, value) in JsonNode.Parse(members)!.AsObject()) document[name] = value?.DeepClone();
        return document.ToJsonString();
    }

    /// <summary>What the player does about a failure: whether the play is over or lost.</summary>
    private static string Meaning(Exception error) => $"{PlaybackServerEnds.From(error)} {PlaybackSessionLoss.IsLost(error)}";

    /// <summary>
    /// What the player's log says of it. A problem document without a word is now taken for none, so the log no longer shows how
    /// empty it was.
    /// </summary>
    private static string LogWords(Exception error) => error switch
    {
        AggregateException => StayedBusy,
        Problem problem when (problem.Type ?? problem.Title ?? problem.Detail) is not null =>
            $"{PlaybackProblemLog.Describe(problem)} {string.Join(';', problem.Errors?.Select(entry => $"{entry.Location}={entry.Code}") ?? [])}",
        _ => "",
    };

    /// <summary>The generated client's own exception for a server that stays busy, without the server's words. Now they are there.</summary>
    private const string StayedBusy = "stayed busy";

    /// <summary>Compares the two, the bodies they sent to the byte, and says for which answer they differ.</summary>
    /// <param name="answer">Also gets the client, for what happens to it while the server thinks.</param>
    private static async Task<SessionOutcome> SameAsync(object about, Func<LoopbackApiRequest, ISessionClient, LoopbackApiAnswer?> answer,
        Func<IPlayerCalls, Task<object?>> scenario)
    {
        var seen = new List<string>();
        void See(string what)
        {
            lock (seen) seen.Add(what);
        }
        try
        {
            var outcome = await SessionComparison.SameAsync((request, client) =>
            {
                See(request.Body);
                return answer(request, client);
            }, async client =>
            {
                try
                {
                    return await scenario(client.Player);
                }
                catch (Exception error)
                {
                    See(Meaning(error));
                    See(LogWords(error));
                    throw;
                }
            });
            // First the class as it was, then today's.
            var (before, now) = (seen[..(seen.Count / 2)], seen[(seen.Count / 2)..]);
            Assert.Equal(before, now.Select((what, index) => before[index] == StayedBusy ? StayedBusy : what));
            return outcome;
        }
        catch (Exception error)
        {
            throw new Xunit.Sdk.XunitException($"With {about}: {error.Message}", error);
        }
    }

    private static Task<SessionOutcome> SameAsync(object about, Func<LoopbackApiRequest, LoopbackApiAnswer?> answer, Func<IPlayerCalls, Task<object?>> scenario) =>
        SameAsync(about, (request, _) => answer(request), scenario);

    /// <summary>Every answer there is for any call, and those that mean something to a player.</summary>
    private static IEnumerable<LoopbackApiAnswer> Answers(string method)
    {
        foreach (var answer in SessionComparison.Answers(Document)) yield return answer;
        foreach (var status in new[] { 404, 409, 410 })
        {
            foreach (var type in new[] { Origin + PlaybackServerEnds.EndedCode, Origin + PlaybackServerEnds.PausedTimeoutCode, Origin + "not_found", "about:blank", "" })
                yield return new(status, $$"""{"type":"{{type}}","title":"Gone","status":{{status}}}""");
            foreach (var reason in new[] { "\"admin\"", "\"no_progress\"", "\"something_new\"", "null" })
                yield return new(status, $$"""{"type":"{{Origin + PlaybackServerEnds.EndedCode}}","title":"Gone","reason":{{reason}}}""");
            yield return new(status);
            yield return new(status, "<html>", "text/html");
        }
        // Reads wait for these before they ask again; the rest is never asked again.
        if (method != "GET") foreach (var status in new[] { 429, 503 }) yield return new(status, Document);
    }

    [Theory]
    [MemberData(nameof(CallNames))]
    public async Task EveryAnswerIsTakenAsBefore(string name)
    {
        var (method, path, run) = Calls[name];
        foreach (var answer in Answers(method))
            await SameAsync(answer, request => request.Path == path ? answer : Document, run);
    }

    [Theory]
    [MemberData(nameof(CallNames))]
    public async Task OddFieldsAreReadAsBefore(string name)
    {
        var (_, path, run) = Calls[name];
        var results = new HashSet<string>();
        for (var seed = 0; seed < 250; seed++)
        {
            var generator = new CatalogAnswerGenerator(new Random(seed));
            var answer = name switch
            {
                "playback.capabilities" => generator.Capabilities(),
                "playback.start" or "playback.replan" => generator.Decision(),
                "playback.markers" => generator.Markers(),
                _ => generator.Receipt(),
            };
            results.Add((await SameAsync($"seed {seed}: {answer}", request => request.Path == path ? answer : Document, run)).Result);
        }
        Assert.InRange(results.Count, 40, 250);
    }

    /// <summary>A start asks for what the server offers, and a replan of its play repeats it.</summary>
    [Fact]
    public async Task APlayAsksForTheSameAsBeforeWhateverTheServerOffers()
    {
        var starts = 0;
        for (var seed = 0; seed < 300; seed++)
        {
            var random = new Random(seed);
            var generator = new CatalogAnswerGenerator(random);
            var offered = generator.Pick(generator.Capabilities(), Document, Document.Replace("\"sequenced_progress_v1\"",
                """ "sequenced_progress_v1","subrip_sidecar_v1","connection_speed_v1" """, StringComparison.Ordinal));
            var decision = generator.Decision();
            var (metered, estimates, unlimited, reading) = (random.Next(4) == 0, random.Next(4) != 0, random.Next(4) == 0, random.Next(4) != 0);
            var outcome = await SameAsync($"seed {seed}: {offered}", request => request.Path == Capabilities ? offered : decision, async player =>
            {
                player.Speed.Metered = metered;
                player.Speed.EstimatesEnabled = estimates;
                player.Speed.IgnoreLimits = unlimited;
                // As new as a reading may be, so that no limit on its age makes the two differ.
                if (reading) player.Speed.Update(null, new() { Probe = new(40_000, false, DateTimeOffset.UtcNow.AddMinutes(4), null) });
                var started = await player.StartAsync(Start);
                return (started, await player.ReplanAsync(Session, Replan));
            });
            starts += outcome.Requests.Count(request => request.Method == "POST") / 2;
        }
        Assert.InRange(starts, 150, 299);
    }

    [Theory]
    [MemberData(nameof(CallNames))]
    public Task ARedirectIsFollowedAsBefore(string name)
    {
        var (_, path, run) = Calls[name];
        return SameWhenRedirectedAsync(path, Document, (about, answer) => SameAsync(about, answer, run));
    }

    /// <summary>Every redirect of a call, on the server and to another host, with what may be at its end.</summary>
    /// <param name="document">A good answer to the call, and to what else it asks.</param>
    /// <param name="same">Compares the call before and now with these answers.</param>
    internal static async Task SameWhenRedirectedAsync(string path, string document, Func<object, Func<LoopbackApiRequest, LoopbackApiAnswer?>, Task> same)
    {
        LoopbackApiAnswer[] ends = [document, new(200), new(401, document), new(410, document), new(200, "<html>", "text/html")];
        foreach (var end in ends)
        {
            var asked = 0;
            using var other = LoopbackApiServer.Of(_ => Task.FromResult<LoopbackApiAnswer?>(end));
            foreach (var target in new[] { "/moved?x=1", other.Uri + "moved" })
            {
                foreach (var status in new[] { 301, 302, 303, 307, 308 })
                {
                    var answer = new LoopbackApiAnswer(status) { Headers = [("Location", target)] };
                    await same((answer, target, end), request => request.Path == path ? answer : request.Path == "/moved" ? end : document);
                    // What reached the other host is the same, and nothing of the login or the play is in it.
                    var there = other.Requests[asked..];
                    asked += there.Length;
                    Assert.Equal(0, there.Length % 2);
                    Assert.All(there, request => Assert.DoesNotContain(request.Headers, header =>
                        header.Key.StartsWith("X-", StringComparison.OrdinalIgnoreCase) || header.Key.Equals("Authorization", StringComparison.OrdinalIgnoreCase)));
                    Assert.All(there, request => Assert.Empty(request.Body));
                }
            }
        }
    }

    [Theory]
    [MemberData(nameof(CallNames))]
    public async Task ALostConnectionIsTakenAsBefore(string name)
    {
        var (method, path, run) = Calls[name];
        // A stop was sent once more by the request layer; now it is sent once (PlayerSentOnceTests).
        if (method == "DELETE") return;
        var outcome = await SameAsync(name, request => request.Path == path ? LoopbackApiAnswer.Lost : Document, run);
        Assert.IsType<HttpRequestException>(outcome.Error);
    }

    /// <summary>Only the player sends a start, a replan or a stop again. For any other call a rejected login is renewed.</summary>
    [Theory]
    [MemberData(nameof(CallNames))]
    public async Task ARejectedLoginIsTakenAsBefore(string name)
    {
        var (_, path, run) = Calls[name];
        var outcome = await SameAsync(name, request => request.Path == path && request.Bearer == "old-at" ? new LoopbackApiAnswer(401, Document) : Document, run);
        var isRenewed = name is "playback.capabilities" or "playback.progress" or "playback.markers";
        Assert.Equal(isRenewed ? 2 : 1, outcome.Requests.Count(request => request.Path == path));
        Assert.Equal(isRenewed, outcome.Error is null);
    }

    /// <summary>The viewer changes while the server thinks: the answer is nobody's, but a refusal is told.</summary>
    [Theory]
    [MemberData(nameof(CallNames))]
    public async Task AnAnswerForAnotherViewerIsTakenAsBefore(string name)
    {
        var (_, path, run) = Calls[name];
        // Not a busy server: Rust asks one again without looking who acts by then. Only reads are asked again, with the login they began with.
        LoopbackApiAnswer[] answers = [Document, new(200), new(401, Document), new(410, Document), new(500, "<html>", "text/html")];
        foreach (var answer in answers)
        {
            var outcome = await SameAsync(answer, (request, client) =>
            {
                if (request.Path != path) return Document;
                client.UseProfile("other");
                return answer;
            }, run);
            Assert.NotNull(outcome.Error);
            if (answer.Status == 200) Assert.IsAssignableFrom<OperationCanceledException>(outcome.Error);
        }
    }

    /// <summary>A start whose viewer changed before the server said what it offers sends nothing more.</summary>
    [Fact]
    public async Task AStartForAnotherViewerIsNotSent()
    {
        var outcome = await SameAsync("a change", (request, client) =>
        {
            client.UseProfile("other");
            return Document;
        }, player => player.StartAsync(Start));
        Assert.IsAssignableFrom<OperationCanceledException>(outcome.Error);
        Assert.Equal("GET", Assert.Single(outcome.Requests).Method);
    }

    /// <summary>A play's address, its grants and the login stay out of what a failure says, in a log line above all.</summary>
    [Theory]
    [MemberData(nameof(CallNames))]
    public async Task NoFailureShowsASecret(string name)
    {
        var (_, path, run) = Calls[name];
        var failures = 0;
        var broken = """{"playback_plan":{"stream":{"url":"/stream?grant=SECRET","headers":{"X-Grant":"SECRET"}}},"terminal":{"message":"SECRET"},SECRET}""";
        foreach (var answer in SessionComparison.FailuresWith(Secret).Append(new(200, broken.Replace("SECRET", Secret))))
        {
            using var server = LoopbackApiServer.Of(request => Task.FromResult<LoopbackApiAnswer?>(request.Path == path ? answer : Document));
            using var client = SessionComparison.SignedIn(false, server.Uri);
            client.Restore($"{Secret}-rt", $"{Secret}-at", SessionComparison.Now.AddHours(1), "viewer", $"{Secret}-proof");

            if (await Record.ExceptionAsync(() => run(client.Player)) is not { } error) continue;
            failures++;
            Assert.DoesNotContain(Secret, error.ToString());
            Assert.DoesNotContain(Secret, Meaning(error));
            if (error is Problem problem) Assert.DoesNotContain(Secret, $"{problem.Type} {problem.Title} {problem.Detail}");
        }
        Assert.NotEqual(0, failures);
    }

    [Fact]
    public void WhatHoldsAPlaysAddressDoesNotShowItAsText()
    {
        var plan = new PlaybackPlan
        {
            SessionId = Secret, PlanAttemptKey = Secret, Stream = new() { Url = Secret, Headers = new() { ["X-Grant"] = Secret } },
            Subtitle = new() { Artifact = new() { Url = Secret }, Inventory = [new() { Url = Secret, FontBundleUrl = Secret }] },
        };
        object[] holders =
        [
            plan, plan.Stream, plan.Stream.Headers, plan.Subtitle, plan.Subtitle.Artifact, plan.Subtitle.Inventory[0],
            new PlaybackDecision { SessionId = Secret, PlaybackPlan = plan, Terminal = new() { Message = Secret } }, new Terminal { Message = Secret },
            new ServerPlaybackCapabilities { BandwidthProbeUrl = Secret, InstallationId = Secret }, new PlaybackMutation { StopId = Secret },
        ];
        Assert.All(holders, holder => Assert.DoesNotContain(Secret, holder.ToString()));
    }
}
