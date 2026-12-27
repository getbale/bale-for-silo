using System.Net;
using System.Text;
using System.Text.Json;
using Bale.Core.Connection;
using Bale.Core.Playback;
using Bale.Core.Tests.Reference;
using static Bale.Core.Tests.PlaybackTestSupport;

namespace Bale.Core.Tests;

/// <summary>
/// The reporter against the C# one it was (<see cref="PlaybackProgressReporterReference"/>): the same questions, the same
/// answers of the server, and after each the same requests and the same journal.
/// </summary>
public sealed class RustPortProgressDifferentialTests
{
    private static readonly double[] PositionEdges =
    [
        double.NaN, BitConverter.Int64BitsToDouble(0x7ff8000000000001),
        double.PositiveInfinity, double.NegativeInfinity,
        -0.0, 0.0, -double.Epsilon, double.Epsilon,
        -1.0, 1.0, 9.99, Math.BitDecrement(10.0), 10.0, Math.BitIncrement(10.0),
        19.99, 20.0, 42.5, double.MaxValue, -double.MaxValue,
    ];

    private const int Steps = 2500;

    [Fact]
    public async Task RandomReporterSequencesMatchReference()
    {
        var random = new Random(702);
        using var rustFile = new JournalFile();
        var refJournal = new InMemoryPlaybackJournal();
        var rustHandler = new ScriptedMutationHandler();
        var refHandler = new ScriptedMutationHandler();

        using var rustServer = new HandlerServer(rustHandler);

        using var rustClient = Create(rustServer);
        using var refServer = new HandlerServer(refHandler);
        using var refClient = Create(refServer);
        var owner = new PlaybackJournalOwner(rustClient.Server.AbsoluteUri, "login", "account", "profile", "installation");
        var otherOwner = owner with { AccountId = "other-account" };

        var rustReporter = rustClient.Playback.CreateProgressReporter(new Installation(), rustFile.Path, "login");
        var refReporter = CreateReference(refClient, refJournal, owner);

        var activeIds = new List<string>();
        var nextSessionIndex = 0;
        var currentPosition = 0.0;
        var currentPaused = false;

        // Seeded steps covering attach, record, pause/resume, seek, progress,
        // stop, transient failures/retries, 404/500/bad-receipts, crash/restart, and replay.
        for (var step = 0; step < Steps; step++)
        {
            var action = random.Next(100);

            if (activeIds.Count == 0 || action < 10)
            {
                // Attach a new session (occasionally seed an other-owner entry first)
                var id = $"sess-{nextSessionIndex++}";
                var startPos = PickPosition(random, allowInvalid: random.Next(12) == 0);
                var startPaused = random.Next(2) == 1;
                if (random.Next(15) == 0)
                {
                    var foreign = new PlaybackJournalEntry(otherOwner, $"foreign-{step}")
                    {
                        LastPosition = new(5.25, false),
                        Terminal = random.Next(2) == 0,
                    };
                    rustReporter.Dispose();
                    await rustFile.Journal.WriteAsync([.. await rustFile.Journal.ReadAsync(), foreign]);
                    await refJournal.WriteAsync([.. await refJournal.ReadAsync(), foreign]);
                    // Recreate both reporters so both reload from the journal with the foreign entry.
                    rustReporter = rustClient.Playback.CreateProgressReporter(new Installation(), rustFile.Path, "login");
                    refReporter = CreateReference(refClient, refJournal, owner);
                    activeIds.Clear();
                }

                var rustErr = await CatchAsync(() => rustReporter.AttachSessionAsync(id, startPos, startPaused));
                var refErr = await CatchAsync(() => refReporter.AttachSessionAsync(id, startPos, startPaused));
                AssertSameError(refErr, rustErr);
                if (rustErr is null)
                {
                    activeIds.Add(id);
                    currentPosition = startPos;
                    currentPaused = startPaused;
                }
            }
            else if (action < 42)
            {
                // RecordPosition: small tick, seek, pause flip, or invalid position
                var id = activeIds[random.Next(activeIds.Count)];
                var mode = random.Next(5);
                var pos = mode switch
                {
                    0 => currentPosition + random.NextDouble() * 4.0,
                    1 => Math.Max(0, currentPosition - random.NextDouble() * 25.0),
                    2 => currentPosition + 10.0 + (random.Next(3) - 1) * 1e-6,
                    3 => currentPosition,
                    _ => PickPosition(random, allowInvalid: random.Next(5) == 0),
                };
                var paused = random.Next(4) == 0 ? !currentPaused : currentPaused;
                var rustErr = await CatchAsync(() => rustReporter.RecordPositionAsync(id, pos, paused));
                var refErr = await CatchAsync(() => refReporter.RecordPositionAsync(id, pos, paused));
                AssertSameError(refErr, rustErr);
                if (rustErr is null)
                {
                    currentPosition = pos;
                    currentPaused = paused;
                }
            }
            else if (action < 78)
            {
                // Forced ReportProgressAsync (with possible lost reply / stale_sample / inconsistent receipt)
                var id = activeIds[random.Next(activeIds.Count)];
                var pos = PickPosition(random, allowInvalid: random.Next(15) == 0);
                var paused = random.Next(2) == 1;
                var script = PickProgressResponseScript(random);
                rustHandler.Enqueue(script);
                refHandler.Enqueue(script);

                var rustErr = await CatchAsync(() => rustReporter.ReportProgressAsync(id, pos, paused));
                var refErr = await CatchAsync(() => refReporter.ReportProgressAsync(id, pos, paused));
                AssertSameError(refErr, rustErr);
            }
            else if (action < 90)
            {
                // StopAsync with possible 503 retries, HttpRequestException, 404, 500, replayed, or wrong stop_id
                var id = activeIds[random.Next(activeIds.Count)];
                var pos = PickPosition(random, allowInvalid: random.Next(15) == 0);
                var paused = random.Next(2) == 1;
                var script = PickStopResponseScript(random);
                rustHandler.Enqueue(script);
                refHandler.Enqueue(script);

                var rustErr = await CatchAsync(() => rustReporter.StopAsync(id, pos, paused));
                var refErr = await CatchAsync(() => refReporter.StopAsync(id, pos, paused));
                AssertSameError(refErr, rustErr);
            }
            else if (action < 95)
            {
                // Simulated process crash & restart over the persisted journal
                rustReporter.Dispose();
                rustReporter = rustClient.Playback.CreateProgressReporter(new Installation(), rustFile.Path, "login");
                refReporter = CreateReference(refClient, refJournal, owner);
                activeIds.Clear();
            }
            else
            {
                // ReplayAsync (including capabilities mismatch or stop failures)
                var capMismatch = random.Next(6) == 0;
                var script = PickReplayScript(random, capMismatch);
                rustHandler.Enqueue(script);
                refHandler.Enqueue(script);

                var (rustSettled, rustErr) = await CatchAsync(() => rustReporter.ReplayAsync());
                var (refSettled, refErr) = await CatchAsync(() => refReporter.ReplayAsync());
                AssertSameError(refErr, rustErr);
                Assert.Equal(refSettled, rustSettled);
            }

            // Clear any unconsumed scripted responses before the next step.
            rustHandler.ClearQueue();
            refHandler.ClearQueue();

            AssertSameJournal(await refJournal.ReadAsync(), await rustFile.Journal.ReadAsync());
            AssertSameRequests(refHandler, rustHandler);
        }
    }

    private static PlaybackProgressReporterReference CreateReference(
        SiloClient client, IPlaybackJournal journal, PlaybackJournalOwner owner)
    {
        var scope = new PlaybackRequestScope(owner.AccountId, owner.ProfileId, new ProfileRequestOption(owner.ProfileId, isCurrent: () => true));
        return new PlaybackProgressReporterReference(client.Playback, journal, owner, scope, new ImmediateClock());
    }

    private static double PickPosition(Random random, bool allowInvalid)
    {
        if (allowInvalid) return PositionEdges[random.Next(PositionEdges.Length)];
        return random.Next(6) switch
        {
            0 => 0.0,
            1 => -0.0,
            2 => 10.0,
            3 => Math.BitDecrement(10.0),
            _ => Math.Round(random.NextDouble() * 3600, 3),
        };
    }

    private static List<ResponseMode> PickProgressResponseScript(Random random)
    {
        var list = new List<ResponseMode>(3);
        for (var i = 0; i < 3; i++)
        {
            list.Add(random.Next(10) switch
            {
                0 => ResponseMode.ThrowHttp,
                1 => ResponseMode.StaleSampleAdvance,
                2 => ResponseMode.BadProgressOutcome,
                3 => ResponseMode.ProgressRegressedSeq,
                4 => ResponseMode.ProgressMismatchedPosition,
                5 => ResponseMode.ProgressReplayed,
                _ => ResponseMode.DefaultOk,
            });
        }
        return list;
    }

    private static List<ResponseMode> PickStopResponseScript(Random random)
    {
        var list = new List<ResponseMode>(4);
        for (var i = 0; i < 4; i++)
        {
            list.Add(random.Next(10) switch
            {
                0 => ResponseMode.Status503,
                1 => ResponseMode.ThrowHttp,
                2 => ResponseMode.Status404,
                3 => ResponseMode.Status500,
                4 => ResponseMode.StopReplayedOtherId,
                5 => ResponseMode.StopWrongId,
                _ => ResponseMode.DefaultOk,
            });
        }
        return list;
    }

    private static List<ResponseMode> PickReplayScript(Random random, bool capMismatch)
    {
        var list = new List<ResponseMode>
        {
            capMismatch ? ResponseMode.CapabilitiesMismatch : ResponseMode.DefaultOk,
        };
        for (var i = 0; i < 16; i++)
        {
            list.Add(random.Next(8) switch
            {
                0 => ResponseMode.Status503,
                1 => ResponseMode.Status404,
                2 => ResponseMode.StopReplayedOtherId,
                3 => ResponseMode.StopWrongId,
                _ => ResponseMode.DefaultOk,
            });
        }
        return list;
    }

    private static async Task<Exception?> CatchAsync(Func<Task> action)
    {
        try { await action(); return null; }
        catch (Exception ex) { return ex; }
    }

    private static async Task<(T Result, Exception? Error)> CatchAsync<T>(Func<Task<T>> action)
    {
        try { return (await action(), null); }
        catch (Exception ex) { return (default!, ex); }
    }

    private static void AssertSameError(Exception? expected, Exception? actual)
    {
        Assert.Equal(expected?.GetType(), actual?.GetType());
        if (expected is not null) Assert.Equal(expected.Message, actual!.Message);
    }

    private static void AssertSameJournal(IReadOnlyList<PlaybackJournalEntry> expected, IReadOnlyList<PlaybackJournalEntry> actual)
    {
        Assert.Equal(expected.Count, actual.Count);
        for (var i = 0; i < expected.Count; i++)
        {
            var e = expected[i];
            var a = actual[i];
            Assert.Equal(e.Owner, a.Owner);
            Assert.Equal(e.SessionId, a.SessionId);
            Assert.Equal(e.Sequence, a.Sequence);
            Assert.Equal(e.Terminal, a.Terminal);

            Assert.Equal(e.LastPosition is null, a.LastPosition is null);
            if (e.LastPosition is not null)
            {
                SameBits(e.LastPosition.Position, a.LastPosition!.Position);
                Assert.Equal(e.LastPosition.IsPaused, a.LastPosition.IsPaused);
            }

            Assert.Equal(e.Progress is null, a.Progress is null);
            if (e.Progress is not null)
            {
                Assert.Equal(e.Progress.InstallationId, a.Progress!.InstallationId);
                Assert.Equal(e.Progress.Sequence, a.Progress.Sequence);
                SameBits(e.Progress.Position, a.Progress.Position);
                Assert.Equal(e.Progress.IsPaused, a.Progress.IsPaused);
            }

            Assert.Equal(e.Stop is null, a.Stop is null);
            if (e.Stop is not null)
            {
                Assert.Equal(e.Stop.InstallationId, a.Stop!.InstallationId);
                Assert.True(Guid.TryParse(a.Stop.StopId, out _));
                Assert.Equal(e.Stop.Sequence, a.Stop.Sequence);
                SameBits(e.Stop.Position, a.Stop.Position);
                Assert.Equal(e.Stop.IsPaused, a.Stop.IsPaused);
            }
        }
    }

    private static void AssertSameRequests(ScriptedMutationHandler expected, ScriptedMutationHandler actual)
    {
        Assert.Equal(expected.Records.Count, actual.Records.Count);
        for (var i = expected.CheckedCount; i < expected.Records.Count; i++)
        {
            var e = expected.Records[i];
            var a = actual.Records[i];
            Assert.Equal(e.Method, a.Method);
            Assert.Equal(e.Path, a.Path);
            Assert.Equal(e.Sequence, a.Sequence);
            SameBits(e.Position, a.Position);
            Assert.Equal(e.IsPaused, a.IsPaused);
            Assert.Equal(e.HasStopId, a.HasStopId);
        }
        expected.CheckedCount = expected.Records.Count;
        actual.CheckedCount = actual.Records.Count;
    }

    private static void SameBits(double? expected, double? actual)
    {
        // Rust writes no minus before a zero.
        long? eb = expected is { } ev ? BitConverter.DoubleToInt64Bits(ev + 0.0) : null;
        long? ab = actual is { } av ? BitConverter.DoubleToInt64Bits(av) : null;
        Assert.Equal(eb, ab);
    }

    private enum ResponseMode
    {
        DefaultOk,
        ThrowHttp,
        Status404,
        Status500,
        Status503,
        StaleSampleAdvance,
        BadProgressOutcome,
        ProgressRegressedSeq,
        ProgressMismatchedPosition,
        ProgressReplayed,
        StopReplayedOtherId,
        StopWrongId,
        CapabilitiesMismatch,
    }

    private sealed record RequestRecord(HttpMethod Method, string Path, long? Sequence, double? Position, bool? IsPaused, bool HasStopId);

    /// <summary>The C# reporter doesn't wait before it sends a stop again. Rust does: its own tests look at the time.</summary>
    private sealed class ImmediateClock : TimeProvider
    {
        public override ITimer CreateTimer(TimerCallback callback, object? state, TimeSpan dueTime, TimeSpan period) =>
            base.CreateTimer(callback, state, TimeSpan.Zero, period);
    }

    private sealed class ScriptedMutationHandler : HttpMessageHandler
    {
        private readonly Queue<ResponseMode> _queue = new();
        public List<RequestRecord> Records { get; } = [];
        public int CheckedCount { get; set; }

        public void Enqueue(IEnumerable<ResponseMode> modes)
        {
            foreach (var mode in modes) _queue.Enqueue(mode);
        }

        public void ClearQueue() => _queue.Clear();

        protected override async Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken cancellationToken)
        {
            var body = request.Content is null ? null : await request.Content.ReadAsStringAsync(cancellationToken);
            using var doc = JsonDocument.Parse(body ?? "{}");
            var root = doc.RootElement;
            long? seq = root.TryGetProperty("sequence", out var s) && s.ValueKind == JsonValueKind.Number ? s.GetInt64() : null;
            double? pos = root.TryGetProperty("position", out var p) && p.ValueKind == JsonValueKind.Number ? p.GetDouble() : null;
            bool? paused = root.TryGetProperty("is_paused", out var b) && b.ValueKind is JsonValueKind.True or JsonValueKind.False ? b.GetBoolean() : null;
            var hasStopId = root.TryGetProperty("stop_id", out var sid) && sid.ValueKind == JsonValueKind.String && !string.IsNullOrEmpty(sid.GetString());
            Records.Add(new RequestRecord(request.Method, request.RequestUri!.AbsolutePath, seq, pos, paused, hasStopId));

            var mode = _queue.Count > 0 ? _queue.Dequeue() : ResponseMode.DefaultOk;
            if (mode == ResponseMode.ThrowHttp) throw new HttpRequestException("Simulated network drop");
            if (mode == ResponseMode.Status404) return Json(HttpStatusCode.NotFound, """{"title":"Not found","status":404}""");
            if (mode == ResponseMode.Status500) return Json(HttpStatusCode.InternalServerError, """{"title":"Server error","status":500}""");
            if (mode == ResponseMode.Status503) return Json(HttpStatusCode.ServiceUnavailable, """{"title":"Unavailable","status":503}""");

            if (request.Method == HttpMethod.Get)
            {
                var caps = mode == ResponseMode.CapabilitiesMismatch
                    ? Capabilities.Replace("\"installation\"", "\"other-installation\"")
                    : Capabilities;
                return Json(HttpStatusCode.OK, caps);
            }

            if (request.Method == HttpMethod.Delete)
            {
                var stopIdJson = root.GetProperty("stop_id").GetRawText();
                return mode switch
                {
                    ResponseMode.StopReplayedOtherId => Json(HttpStatusCode.OK, """{"outcome":"replayed","stop_id":"winning-stop"}"""),
                    ResponseMode.StopWrongId => Json(HttpStatusCode.OK, """{"outcome":"stopped","stop_id":"wrong-stop"}"""),
                    _ => Json(HttpStatusCode.OK, $$$"""{"outcome":"stopped","stop_id":{{{stopIdJson}}}}"""),
                };
            }

            var seqRaw = root.GetProperty("sequence").GetInt64();
            var posRaw = root.GetProperty("position").GetRawText();
            var pausedRaw = root.GetProperty("is_paused").GetRawText();
            return mode switch
            {
                ResponseMode.StaleSampleAdvance => Json(HttpStatusCode.OK,
                    $$$"""{"outcome":"stale_sample","accepted":{"sequence":{{{seqRaw + 3}}},"position":123.5,"is_paused":true}}"""),
                ResponseMode.BadProgressOutcome => Json(HttpStatusCode.OK,
                    $$$"""{"outcome":"stopped","accepted":{"sequence":{{{seqRaw}}},"position":{{{posRaw}}},"is_paused":{{{pausedRaw}}}}}"""),
                ResponseMode.ProgressRegressedSeq => Json(HttpStatusCode.OK,
                    $$$"""{"outcome":"applied","accepted":{"sequence":{{{Math.Max(0, seqRaw - 1)}}},"position":{{{posRaw}}},"is_paused":{{{pausedRaw}}}}}"""),
                ResponseMode.ProgressMismatchedPosition => Json(HttpStatusCode.OK,
                    $$$"""{"outcome":"applied","accepted":{"sequence":{{{seqRaw}}},"position":{{{root.GetProperty("position").GetDouble() + 1}}},"is_paused":{{{pausedRaw}}}}}"""),
                ResponseMode.ProgressReplayed => Json(HttpStatusCode.OK,
                    $$$"""{"outcome":"replayed","accepted":{"sequence":{{{seqRaw}}},"position":{{{posRaw}}},"is_paused":{{{pausedRaw}}}}}"""),
                _ => Json(HttpStatusCode.OK,
                    $$$"""{"outcome":"applied","accepted":{"sequence":{{{seqRaw}}},"position":{{{posRaw}}},"is_paused":{{{pausedRaw}}}}}"""),
            };
        }

        private static HttpResponseMessage Json(HttpStatusCode status, string body) => new(status)
        {
            Content = new StringContent(body, Encoding.UTF8, (int)status >= 400 ? "application/problem+json" : "application/json"),
        };
    }
}
