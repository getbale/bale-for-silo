using System.Net;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;
using Bale.Core.Connection;
using Bale.Core.Native;
using Bale.Core.Playback;
using Bale.Core.Tests.Reference;
using static Bale.Core.Tests.PlaybackTestSupport;

namespace Bale.Core.Tests;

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

    private static readonly long[] SequenceEdges =
    [
        long.MinValue, -2, -1, 0, 1, 2, 10, 100, long.MaxValue - 2, long.MaxValue - 1, long.MaxValue,
    ];

    [Fact]
    public void NativeLayoutsMatch()
    {
        Assert.Equal(16, Marshal.SizeOf<NativeProgressPosition>());
        Assert.Equal(8, Marshal.OffsetOf<NativeProgressPosition>(nameof(NativeProgressPosition.IsPaused)).ToInt32());
        Assert.Equal(9, Marshal.OffsetOf<NativeProgressPosition>(nameof(NativeProgressPosition.HasValue)).ToInt32());

        Assert.Equal(16, Marshal.SizeOf<NativeNextSequenceResult>());
        Assert.Equal(8, Marshal.OffsetOf<NativeNextSequenceResult>(nameof(NativeNextSequenceResult.Ok)).ToInt32());

        Assert.Equal(48, Marshal.SizeOf<NativeProgressReceiptArgs>());
        Assert.Equal(8, Marshal.OffsetOf<NativeProgressReceiptArgs>(nameof(NativeProgressReceiptArgs.SentPosition)).ToInt32());
        Assert.Equal(16, Marshal.OffsetOf<NativeProgressReceiptArgs>(nameof(NativeProgressReceiptArgs.EntrySequence)).ToInt32());
        Assert.Equal(24, Marshal.OffsetOf<NativeProgressReceiptArgs>(nameof(NativeProgressReceiptArgs.AcceptedSequence)).ToInt32());
        Assert.Equal(32, Marshal.OffsetOf<NativeProgressReceiptArgs>(nameof(NativeProgressReceiptArgs.AcceptedPosition)).ToInt32());
        Assert.Equal(40, Marshal.OffsetOf<NativeProgressReceiptArgs>(nameof(NativeProgressReceiptArgs.Outcome)).ToInt32());
        Assert.Equal(41, Marshal.OffsetOf<NativeProgressReceiptArgs>(nameof(NativeProgressReceiptArgs.SentIsPaused)).ToInt32());
        Assert.Equal(42, Marshal.OffsetOf<NativeProgressReceiptArgs>(nameof(NativeProgressReceiptArgs.HasAcceptedSequence)).ToInt32());
        Assert.Equal(43, Marshal.OffsetOf<NativeProgressReceiptArgs>(nameof(NativeProgressReceiptArgs.HasAcceptedPosition)).ToInt32());
        Assert.Equal(44, Marshal.OffsetOf<NativeProgressReceiptArgs>(nameof(NativeProgressReceiptArgs.HasAcceptedIsPaused)).ToInt32());
        Assert.Equal(45, Marshal.OffsetOf<NativeProgressReceiptArgs>(nameof(NativeProgressReceiptArgs.AcceptedIsPaused)).ToInt32());

        Assert.Equal(24, Marshal.SizeOf<NativeStopPlanResult>());
        Assert.Equal(8, Marshal.OffsetOf<NativeStopPlanResult>(nameof(NativeStopPlanResult.StopSequence)).ToInt32());
        Assert.Equal(16, Marshal.OffsetOf<NativeStopPlanResult>(nameof(NativeStopPlanResult.Status)).ToInt32());
        Assert.Equal(17, Marshal.OffsetOf<NativeStopPlanResult>(nameof(NativeStopPlanResult.HasStopSequence)).ToInt32());

        Assert.Equal(8, Marshal.SizeOf<NativeStopErrorResult>());
        Assert.Equal(4, Marshal.OffsetOf<NativeStopErrorResult>(nameof(NativeStopErrorResult.Action)).ToInt32());

        Assert.Equal(3, Marshal.SizeOf<NativeJournalSaveEntry>());
        Assert.Equal(1, Marshal.OffsetOf<NativeJournalSaveEntry>(nameof(NativeJournalSaveEntry.IsCurrentOwner)).ToInt32());
        Assert.Equal(2, Marshal.OffsetOf<NativeJournalSaveEntry>(nameof(NativeJournalSaveEntry.IsTerminal)).ToInt32());
    }

    [Fact]
    public void PureRulesMatchReferenceOnEdgesAndRandomInputs()
    {
        var random = new Random(701);

        foreach (var position in PositionEdges)
        {
            var expectedValid = double.IsFinite(position) && position >= 0;
            Assert.Equal(expectedValid, BaleCorePlaybackProgress.IsValidPosition(position));
        }

        foreach (var sequence in SequenceEdges)
        {
            var expectedOk = sequence is >= 0 and < long.MaxValue;
            var actualOk = BaleCorePlaybackProgress.TryNextSequence(sequence, out var next);
            Assert.Equal(expectedOk, actualOk);
            if (expectedOk) Assert.Equal(sequence + 1, next);
        }

        foreach (var savedPos in PositionEdges)
        foreach (var pos in PositionEdges)
        {
            for (var sp = 0; sp < 2; sp++)
            for (var p = 0; p < 2; p++)
            {
                var saved = new PlaybackPosition(savedPos, sp == 1);
                var current = new PlaybackPosition(pos, p == 1);
                var expectedRecord = saved.IsPaused != current.IsPaused
                    || Math.Abs(current.Position - saved.Position) >= PlaybackProgressReporterReference.PositionRecordIntervalSeconds;
                Assert.Equal(expectedRecord, BaleCorePlaybackProgress.ShouldRecordPosition(saved, current.Position, current.IsPaused));

                var expectedSave = saved != current;
                Assert.Equal(expectedSave, BaleCorePlaybackProgress.ShouldSaveLastPosition(saved, current));
            }
        }
        Assert.True(BaleCorePlaybackProgress.ShouldRecordPosition(null, 0, false));
        Assert.True(BaleCorePlaybackProgress.ShouldSaveLastPosition(null, new(0, false)));

        foreach (var ticks in new[] { long.MinValue, -1, 0, TimeSpan.FromSeconds(9.9999999).Ticks, TimeSpan.FromSeconds(10).Ticks - 1, TimeSpan.FromSeconds(10).Ticks, TimeSpan.FromSeconds(10).Ticks + 1, long.MaxValue })
            Assert.Equal(TimeSpan.FromTicks(ticks) >= PlaybackProgressReporterReference.ProgressReportInterval,
                BaleCorePlaybackProgress.IsReportDue(TimeSpan.FromTicks(ticks)));

        for (var mask = 0; mask < 16; mask++)
        {
            var sameOwner = (mask & 1) != 0;
            var isTerminal = (mask & 2) != 0;
            var isLive = (mask & 4) != 0;
            var hasStop = (mask & 8) != 0;
            Assert.Equal(isLive && !isTerminal && !hasStop,
                BaleCorePlaybackProgress.IsActiveEntry(isLive, isTerminal, hasStop));
            Assert.Equal(sameOwner && !isTerminal && (!isLive || hasStop),
                BaleCorePlaybackProgress.IsReplayableEntry(sameOwner, isTerminal, isLive, hasStop));
        }

        string?[] progressOutcomes = ["applied", "replayed", "stale_sample", "stopped", "", null];
        for (var i = 0; i < 4000; i++)
        {
            var sentSeq = random.Next(0, 10) == 0 ? SequenceEdges[random.Next(SequenceEdges.Length)] : random.NextInt64(0, 50);
            var sentPos = random.Next(0, 5) == 0 ? PositionEdges[random.Next(PositionEdges.Length)] : random.NextDouble() * 500;
            var sentPaused = random.Next(2) == 1;
            var entrySeq = random.Next(0, 10) == 0 ? SequenceEdges[random.Next(SequenceEdges.Length)] : random.NextInt64(0, 50);
            var outcome = progressOutcomes[random.Next(progressOutcomes.Length)];
            long? accSeq = random.Next(6) == 0 ? null : random.Next(3) == 0 ? sentSeq : sentSeq + random.Next(-2, 5);
            double? accPos = random.Next(6) == 0 ? null : random.Next(2) == 0 ? sentPos : PositionEdges[random.Next(PositionEdges.Length)];
            bool? accPaused = random.Next(6) == 0 ? null : random.Next(2) == 1;

            var sent = new PlaybackProgressV2("inst", sentSeq, sentPos, sentPaused);
            var expectedValid = outcome is ("applied" or "replayed" or "stale_sample")
                && accSeq is { } seq && seq >= sent.Sequence
                && accPos is { } pos && double.IsFinite(pos) && pos >= 0 && accPaused is { } paused
                && !(seq == sent.Sequence && (pos != sent.Position || paused != sent.IsPaused));

            var actualValid = BaleCorePlaybackProgress.TryApplyProgressReceipt(
                sent, entrySeq, outcome, accSeq, accPos, accPaused, out var actualNext);
            Assert.Equal(expectedValid, actualValid);
            if (expectedValid) Assert.Equal(Math.Max(entrySeq, accSeq!.Value), actualNext);
        }

        string?[] stopOutcomes = ["replayed", "stopped", "applied", "", null];
        foreach (var outcome in stopOutcomes)
        foreach (var idMatches in new[] { false, true })
        {
            var expected = outcome == "replayed" || (outcome == "stopped" && idMatches);
            Assert.Equal(expected, BaleCorePlaybackProgress.ValidateStopReceipt(outcome, idMatches));
        }

        var ownerA = new PlaybackJournalOwner("https://silo.example.com/", "login", "account", "profile", "inst");
        var ownerB = ownerA with { ProfileId = "other" };
        for (var i = 0; i < 500; i++)
        {
            var count = random.Next(0, 25);
            var existing = new List<PlaybackJournalEntry>(count);
            for (var j = 0; j < count; j++)
            {
                var owner = random.Next(4) == 0 ? ownerB : ownerA;
                existing.Add(new PlaybackJournalEntry(owner, $"s-{j}")
                {
                    Sequence = j,
                    Terminal = random.Next(3) != 0,
                });
            }
            var targetId = count > 0 && random.Next(2) == 0 ? $"s-{random.Next(count)}" : $"s-new-{i}";
            var newEntry = new PlaybackJournalEntry(random.Next(5) == 0 ? ownerB : ownerA, targetId)
            {
                Sequence = 99,
                Terminal = random.Next(2) == 0,
            };

            var expectedNext = existing
                .Where(old => old.Owner != newEntry.Owner || old.SessionId != newEntry.SessionId)
                .Append(newEntry)
                .ToArray();
            var oldTombstones = expectedNext.Where(old => old.Owner == ownerA && old.Terminal).Reverse().Skip(8).ToHashSet();
            expectedNext = expectedNext.Where(old => !oldTombstones.Contains(old)).ToArray();

            var actualNext = BaleCorePlaybackProgress.PlanJournalSave(existing, ownerA, newEntry);
            Assert.Equal(expectedNext, actualNext);
        }
    }

    [Fact]
    public async Task RandomReporterSequencesMatchReferenceBitForBit()
    {
        var random = new Random(702);
        var rustJournal = new CountingJournal();
        var refJournal = new CountingJournal();
        var rustClock = new InstantDelayClock();
        var refClock = new InstantDelayClock();
        var rustHandler = new ScriptedMutationHandler();
        var refHandler = new ScriptedMutationHandler();

        using var rustServer = new HandlerServer(rustHandler);

        using var rustClient = Create(rustServer);
        using var refServer = new HandlerServer(refHandler);
        using var refClient = Create(refServer);
        var owner = new PlaybackJournalOwner(rustClient.Server.AbsoluteUri, "login", "account", "profile", "installation");
        var otherOwner = owner with { AccountId = "other-account" };

        var rustReporter = rustClient.Playback.CreateProgressReporter(new Installation(), rustJournal, "login", rustClock);
        var refReporter = CreateReference(refClient, refJournal, owner, refClock);

        var activeIds = new List<string>();
        var nextSessionIndex = 0;
        var currentPosition = 0.0;
        var currentPaused = false;

        // 2500 seeded steps covering attach, record, pause/resume, seek, heartbeat, progress,
        // stop, transient failures/retries, 404/500/bad-receipts, crash/restart, and replay.
        for (var step = 0; step < 2500; step++)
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
                    var curRust = (await rustJournal.ReadAsync()).Append(foreign).ToArray();
                    var curRef = (await refJournal.ReadAsync()).Append(foreign).ToArray();
                    await rustJournal.WriteAsync(curRust);
                    await refJournal.WriteAsync(curRef);
                    // Recreate both reporters so both reload from the journal with the foreign entry.
                    rustReporter = rustClient.Playback.CreateProgressReporter(new Installation(), rustJournal, "login", rustClock);
                    refReporter = CreateReference(refClient, refJournal, owner, refClock);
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
            else if (action < 62)
            {
                // Advance clock and call ReportIfDueAsync
                var id = activeIds[random.Next(activeIds.Count)];
                var advance = random.Next(4) switch
                {
                    0 => TimeSpan.FromSeconds(3.5),
                    1 => TimeSpan.FromSeconds(9.999),
                    2 => TimeSpan.FromSeconds(10.0),
                    _ => TimeSpan.FromSeconds(15.25),
                };
                rustClock.Elapsed += advance;
                refClock.Elapsed += advance;
                var script = PickProgressResponseScript(random);
                rustHandler.Enqueue(script);
                refHandler.Enqueue(script);

                var (rustDue, rustErr) = await CatchAsync(() => rustReporter.ReportIfDueAsync(id));
                var (refDue, refErr) = await CatchAsync(() => refReporter.ReportIfDueAsync(id));
                AssertSameError(refErr, rustErr);
                Assert.Equal(refDue, rustDue);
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
                rustReporter = rustClient.Playback.CreateProgressReporter(new Installation(), rustJournal, "login", rustClock);
                refReporter = CreateReference(refClient, refJournal, owner, refClock);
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

            // Verify bit-exact parity of journal, write counts, HTTP requests, and retry delays.
            Assert.Equal(refJournal.Writes, rustJournal.Writes);
            Assert.Equal(refClock.Delays, rustClock.Delays);
            AssertSameJournal(await refJournal.ReadAsync(), await rustJournal.ReadAsync());
            AssertSameRequests(refHandler, rustHandler);
        }
    }

    private static PlaybackProgressReporterReference CreateReference(
        SiloClient client, IPlaybackJournal journal, PlaybackJournalOwner owner, TimeProvider clock)
    {
        var scope = new PlaybackRequestScope(owner.AccountId, owner.ProfileId, new ProfileRequestOption(owner.ProfileId, isCurrent: () => true));
        return new PlaybackProgressReporterReference(client.Playback, journal, owner, scope, clock);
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
        long? eb = expected is { } ev ? BitConverter.DoubleToInt64Bits(ev) : null;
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

    private sealed class InstantDelayClock : TimeProvider
    {
        public TimeSpan Elapsed { get; set; }
        public List<TimeSpan> Delays { get; } = [];
        public override long TimestampFrequency => TimeSpan.TicksPerSecond;
        public override long GetTimestamp() => Elapsed.Ticks;
        public override DateTimeOffset GetUtcNow() => DateTimeOffset.UnixEpoch + Elapsed;

        public override ITimer CreateTimer(TimerCallback callback, object? state, TimeSpan dueTime, TimeSpan period)
        {
            var timer = new ImmediateTimer(this, callback, state);
            if (dueTime != Timeout.InfiniteTimeSpan) timer.Change(dueTime, period);
            return timer;
        }

        private sealed class ImmediateTimer(InstantDelayClock clock, TimerCallback callback, object? state) : ITimer
        {
            private bool _disposed;
            public bool Change(TimeSpan dueTime, TimeSpan period)
            {
                if (_disposed) return false;
                if (dueTime != Timeout.InfiniteTimeSpan)
                {
                    clock.Delays.Add(dueTime);
                    ThreadPool.QueueUserWorkItem(_ =>
                    {
                        if (!_disposed) callback(state);
                    });
                }
                return true;
            }
            public void Dispose() => _disposed = true;
            public ValueTask DisposeAsync() { _disposed = true; return ValueTask.CompletedTask; }
        }
    }

    private sealed class CountingJournal : IPlaybackJournal
    {
        private readonly InMemoryPlaybackJournal _inner = new();
        public int Writes { get; private set; }
        public Task<IReadOnlyList<PlaybackJournalEntry>> ReadAsync(CancellationToken cancellationToken = default) =>
            _inner.ReadAsync(cancellationToken);

        public Task WriteAsync(IReadOnlyList<PlaybackJournalEntry> entries, CancellationToken cancellationToken = default)
        {
            Writes++;
            return _inner.WriteAsync(entries, cancellationToken);
        }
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
