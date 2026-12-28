using System.Globalization;
using Bale.Xbox.Services;

namespace Bale.Core.Tests;

/// <summary>`mem pressure` (docs/ui-memory.md, "Memory pressure"): request forms, the limit − 200 MiB refusal and the wiring.</summary>
public class DebugMemoryPressureTests
{
    private const ulong MiB = DebugMemoryPressurePlan.MiB;
    // Series X with hevcPlayback (AGENTS.md, "Console resource limits").
    private const ulong Limit = 3328 * MiB;

    [Theory]
    [InlineData("cpu", "1", "Cpu", 1)]
    [InlineData("cpu", "512", "Cpu", 512)]
    [InlineData("gpu", "128", "Gpu", 128)]
    [InlineData("gpu", "4096", "Gpu", 4096)]
    [InlineData("action", "release", "Release", 0)]
    public void ARequestIsOneSizeOrRelease(string key, string value, string kind, int mib)
    {
        Assert.True(DebugMemoryPressureRequest.TryParse(new Dictionary<string, string> { [key] = value }, out var request));
        Assert.Equal(new DebugMemoryPressureRequest(Enum.Parse<DebugMemoryPressureKind>(kind), mib), request);
        Assert.Equal((ulong)mib * MiB, request.Bytes);
    }

    [Fact]
    public void InvalidRequestsAreRejected()
    {
        Assert.False(TryParse(new()));
        foreach (var key in new[] { "cpu", "gpu" })
        foreach (var value in new[] { "", "0", "00", "0512", "4097", "9999", "10000", "-1", "+1", " 1", "1 ", "1.0", "1e2", "0x10", "512MiB", "release" })
            Assert.False(TryParse(new() { [key] = value }), key + "=" + value);
        foreach (var value in new[] { "", "Release", "free", "1" })
            Assert.False(TryParse(new() { ["action"] = value }), "action=" + value);
        Assert.False(TryParse(new() { ["cpu"] = "512", ["gpu"] = "512" }));
        Assert.False(TryParse(new() { ["cpu"] = "512", ["action"] = "release" }));
        Assert.False(TryParse(new() { ["mib"] = "512" }));
        Assert.False(TryParse(new() { ["CPU"] = "512" }));
    }

    [Fact]
    public void TheCeilingKeeps200MiBBelowTheLimitAndRoomIsWhatFitsUnderIt()
    {
        Assert.Equal(3128 * MiB, DebugMemoryPressurePlan.Ceiling(Limit));
        Assert.Equal(2660 * MiB, DebugMemoryPressurePlan.Room(468 * MiB, Limit));
        Assert.True(DebugMemoryPressurePlan.Fits(468 * MiB, Limit, 2660 * MiB));
        Assert.False(DebugMemoryPressurePlan.Fits(468 * MiB, Limit, 2660 * MiB + 1));
        // At or above the ceiling nothing fits, without wrapping around.
        Assert.Equal(0ul, DebugMemoryPressurePlan.Room(3128 * MiB, Limit));
        Assert.Equal(0ul, DebugMemoryPressurePlan.Room(3300 * MiB, Limit));
        Assert.Equal(0ul, DebugMemoryPressurePlan.Room(ulong.MaxValue, Limit));
        Assert.False(DebugMemoryPressurePlan.Fits(3128 * MiB, Limit, 1));
        Assert.True(DebugMemoryPressurePlan.Fits(3128 * MiB, Limit, 0));
        // A limit of 200 MiB or less leaves no room at all.
        Assert.Equal(0ul, DebugMemoryPressurePlan.Ceiling(200 * MiB));
        Assert.Equal(0ul, DebugMemoryPressurePlan.Ceiling(0));
        Assert.False(DebugMemoryPressurePlan.Fits(0, 200 * MiB, 1));
        Assert.True(DebugMemoryPressurePlan.Fits(0, ulong.MaxValue, 4096 * MiB));
    }

    [Fact]
    public void ARefusalSaysWhyAndHowMuchFitsNow()
    {
        var usage = 468 * MiB;
        Assert.Null(Refusal(DebugMemoryPressureKind.Cpu, 2660, usage, gpuFresh: true));
        Assert.Equal("refused: +2661 MiB would take App memory from 468.0 MiB to 3129.0 MiB, above the ceiling 3128.0 MiB"
            + " (AppMemoryUsageLimit 3328.0 MiB - 200 MiB); at most 2660 MiB fits now\n",
            Refusal(DebugMemoryPressureKind.Cpu, 2661, usage, gpuFresh: true));
        // Room in part of a MiB rounds down; past the ceiling nothing fits.
        Assert.EndsWith("at most 0 MiB fits now\n", Refusal(DebugMemoryPressureKind.Cpu, 1, 3127 * MiB + MiB / 2, gpuFresh: false));
        Assert.EndsWith("at most 0 MiB fits now\n", Refusal(DebugMemoryPressureKind.Cpu, 1, 3300 * MiB, gpuFresh: false));
        // GPU textures count in the same pool, so the same ceiling applies.
        Assert.Null(Refusal(DebugMemoryPressureKind.Gpu, 2660, usage, gpuFresh: false));
        Assert.NotNull(Refusal(DebugMemoryPressureKind.Gpu, 2661, usage, gpuFresh: false));
        Assert.Null(Refusal(DebugMemoryPressureKind.Gpu, 64, usage, gpuFresh: false));
        // A fresh device starts with its two 64 MiB timing textures, which count toward the first request.
        Assert.Equal("refused: the first gpu request must be at least 128 MiB (its device starts with two 64 MiB copy-timing textures)\n",
            Refusal(DebugMemoryPressureKind.Gpu, 127, usage, gpuFresh: true));
        Assert.Null(Refusal(DebugMemoryPressureKind.Gpu, 128, usage, gpuFresh: true));
        Assert.NotNull(Refusal(DebugMemoryPressureKind.Gpu, 128, 3100 * MiB, gpuFresh: true));
    }

    [Fact]
    public void HeldPressureGoesNearTheLimitOrBelowALowerLimitsCeiling()
    {
        // The ceiling leaves 200 MiB; Bale's own growth may use half of it before the watch drops the pressure.
        Assert.False(DebugMemoryPressurePlan.MustShed(3128 * MiB, Limit));
        Assert.False(DebugMemoryPressurePlan.MustShed(3228 * MiB, Limit));
        Assert.True(DebugMemoryPressurePlan.MustShed(3228 * MiB + 1, Limit));
        Assert.True(DebugMemoryPressurePlan.MustShed(Limit, Limit));
        Assert.True(DebugMemoryPressurePlan.MustShed(ulong.MaxValue, Limit));
        Assert.False(DebugMemoryPressurePlan.AboveCeiling(3128 * MiB, Limit));
        Assert.True(DebugMemoryPressurePlan.AboveCeiling(3128 * MiB + 1, Limit));
        // A limit change to a background-sized limit.
        Assert.True(DebugMemoryPressurePlan.AboveCeiling(470 * MiB, 256 * MiB));
        Assert.False(DebugMemoryPressurePlan.AboveCeiling(470 * MiB, Limit));
    }

    [Fact]
    public void RequestsAreTakenIn64MiBChunks()
    {
        Assert.Equal(Enumerable.Repeat(64 * MiB, 8), DebugMemoryPressurePlan.Chunks(512 * MiB));
        Assert.Equal(new[] { 64 * MiB, 36 * MiB }, DebugMemoryPressurePlan.Chunks(100 * MiB));
        Assert.Equal(new[] { MiB }, DebugMemoryPressurePlan.Chunks(MiB));
        Assert.Empty(DebugMemoryPressurePlan.Chunks(0));
        var all = DebugMemoryPressurePlan.Chunks(4096 * MiB);
        Assert.Equal(64, all.Count);
        Assert.Equal(4096 * MiB, all.Aggregate(0ul, (sum, chunk) => sum + chunk));
    }

    [Fact]
    public void GpuStepsStartAFreshDeviceWithItsTimingPairThenAddOneTextureAtATime()
    {
        Assert.Equal(new[] { (0ul, 128 * MiB) }.Concat(Enumerable.Repeat((64 * MiB, 64 * MiB), 6)),
            DebugMemoryPressurePlan.GpuSteps(512 * MiB, fresh: true));
        Assert.Equal(new[] { (0ul, 128 * MiB) }, DebugMemoryPressurePlan.GpuSteps(128 * MiB, fresh: true));
        Assert.Equal(new[] { (0ul, 128 * MiB), (64 * MiB, 64 * MiB), (8 * MiB, 8 * MiB) },
            DebugMemoryPressurePlan.GpuSteps(200 * MiB, fresh: true));
        Assert.Equal(new[] { (64 * MiB, 64 * MiB), (36 * MiB, 36 * MiB) }, DebugMemoryPressurePlan.GpuSteps(100 * MiB, fresh: false));
        // Refused before this point; no step may create the pair short of a request's size.
        Assert.Empty(DebugMemoryPressurePlan.GpuSteps(127 * MiB, fresh: true));
        foreach (var mib in new ulong[] { 128, 129, 191, 192, 512, 4096 })
            Assert.Equal(mib * MiB, DebugMemoryPressurePlan.GpuSteps(mib * MiB, fresh: true).Aggregate(0ul, (sum, step) => sum + step.Adds));
        // bale_memprobe_step takes whole MiB up to 4096 and splits nothing itself here: at most one 64 MiB texture per call.
        Assert.All(DebugMemoryPressurePlan.GpuSteps(4096 * MiB, fresh: true), step =>
        {
            Assert.Equal(0ul, step.Step % MiB);
            Assert.True(step.Step <= 64 * MiB);
        });
    }

    [Fact]
    public void ReadoutsUseInvariantMiBAndSubtractWhatIsHeld()
    {
        var previous = CultureInfo.CurrentCulture;
        try
        {
            CultureInfo.CurrentCulture = CultureInfo.GetCultureInfo("fr-FR");
            Assert.Equal("held 0.0 MiB (cpu 0.0 MiB in 0 blocks · gpu 0.0 MiB) · App memory without it 468.5 MiB · ceiling 3128.0 MiB"
                + " (limit - 200 MiB) · room 2659.5 MiB", DebugMemoryPressurePlan.Describe(0, 0, 0, 468 * MiB + MiB / 2, Limit));
            Assert.Equal("held 2688.0 MiB (cpu 2560.0 MiB in 40 blocks · gpu 128.0 MiB) · App memory without it 400.0 MiB · ceiling 3128.0 MiB"
                + " (limit - 200 MiB) · room 40.0 MiB", DebugMemoryPressurePlan.Describe(2560 * MiB, 40, 128 * MiB, 3088 * MiB, Limit));
            // Pressure App memory does not (yet) show never gives a negative remainder.
            Assert.Contains("App memory without it 0.0 MiB", DebugMemoryPressurePlan.Describe(512 * MiB, 8, 0, 100 * MiB, Limit));
            Assert.Equal("usage increased to High at 3100.0 MiB of 3328.0 MiB (pressure 2600.0 MiB, without it 500.0 MiB)",
                DebugMemoryPressurePlan.LevelEvent(true, "High", 3100 * MiB, Limit, 2600 * MiB));
            Assert.Equal("usage decreased to Medium at 3000.5 MiB of 3328.0 MiB (pressure 2600.0 MiB, without it 400.5 MiB)",
                DebugMemoryPressurePlan.LevelEvent(false, "Medium", 3000 * MiB + MiB / 2, Limit, 2600 * MiB));
            Assert.Equal("limit changing 3328.0 MiB -> 256.0 MiB at 470.0 MiB, level Low (pressure 0.0 MiB)",
                DebugMemoryPressurePlan.LimitEvent(Limit, 256 * MiB, "Low", 470 * MiB, 0));
            Assert.Contains("from 3127.5 MiB to 3128.5 MiB", Refusal(DebugMemoryPressureKind.Cpu, 1, 3127 * MiB + MiB / 2, gpuFresh: false));
        }
        finally { CultureInfo.CurrentCulture = previous; }
    }

    [Fact]
    public void TheEventLogCountsEachKindAndAgesTheLastOne()
    {
        var log = new DebugMemoryEventLog();
        Assert.Equal("increased=0 decreased=0 limit-changing=0", log.Describe(1_000));
        log.Record(DebugMemoryEvent.Increased, "usage increased to Medium", 10_000);
        log.Record(DebugMemoryEvent.Increased, "usage increased to High", 20_000);
        log.Record(DebugMemoryEvent.Decreased, "usage decreased to Medium", 30_000);
        log.Record(DebugMemoryEvent.LimitChanging, "limit changing", 40_000);
        Assert.Equal("increased=2 decreased=1 limit-changing=1 · last: limit changing, 2 s ago", log.Describe(42_999));
        // A clock read before the event never gives a negative age.
        Assert.EndsWith("limit changing, 0 s ago", log.Describe(39_000));
    }

    [Fact]
    public void TheRouteAllocatesOnAWorkerSharesTheProbeGateAndReleasesWithoutIt()
    {
        var routes = Source("Services/DebugServer.cs");
        Assert.Contains("/mem-pressure", DebugRoutes.KeysOnce);
        Assert.Contains("case (\"GET\" or \"POST\", \"/mem-pressure\"):", routes);
        Assert.Contains("return await MemoryPressureAsync(method, query);", routes);
        Assert.Contains("///   GET  /mem-pressure", routes);
        Assert.Contains("///   POST /mem-pressure?cpu=512", routes);
        // Level and limit events reach the log from the debug server's start.
        var start = routes[routes.IndexOf("public async Task StartAsync()", StringComparison.Ordinal)..];
        Assert.True(start.IndexOf("DebugMemoryPressure.WatchPlatform();", StringComparison.Ordinal) is >= 0 and var watch
            && watch < start.IndexOf("Listen();", StringComparison.Ordinal));

        var memory = Source("Services/DebugServer.Memory.cs");
        var route = memory[memory.IndexOf("MemoryPressureAsync(string method", StringComparison.Ordinal)..];
        Assert.True(route.IndexOf("DebugMemoryPressure.Release(\"request\")", StringComparison.Ordinal)
            < route.IndexOf("Interlocked.CompareExchange(ref _playtestBusy, 1, 0)", StringComparison.Ordinal));
        Assert.Contains("Task.Factory.StartNew(() => DebugMemoryPressure.Allocate(request)", route);
        Assert.Contains("TaskCreationOptions.LongRunning, TaskScheduler.Default", route);
        Assert.Contains("finally { Interlocked.Exchange(ref _playtestBusy, 0); }", route);
        Assert.DoesNotContain("OnUiAsync", route);
        // `mem` shows the level, what is held and the platform's events.
        Assert.Contains(".Append(\" · level \").Append(DebugMemoryPressure.Level(MemoryManager.AppMemoryUsageLevel))", memory);
        Assert.Contains("builder.Append(\"Memory pressure: \").Append(DebugMemoryPressure.Describe(usage, limit))", memory);
        Assert.Contains("builder.Append(\"Memory events: \").Append(DebugMemoryPressure.DescribeEvents())", memory);

        var pressure = Source("Services/DebugMemoryPressure.cs");
        Assert.Contains("NativeMemory.AllocZeroed((nuint)bytes)", pressure);
        Assert.Contains("offset += 4096)", pressure);
        Assert.Contains("MemoryManager.AppMemoryUsageIncreased += OnUsageIncreased;", pressure);
        Assert.Contains("MemoryManager.AppMemoryUsageDecreased += OnUsageDecreased;", pressure);
        Assert.Contains("MemoryManager.AppMemoryUsageLimitChanging += OnLimitChanging;", pressure);
        // The GPU variant reuses bale_gpu's debug memprobe ABI: no new native exports.
        Assert.Contains("new DebugMemprobeGpu(d3d12: false)", pressure);
        Assert.DoesNotContain("DllImport", pressure);
        Assert.DoesNotContain("Dispatcher", pressure);
        Assert.DoesNotContain("OnUiAsync", pressure);

        // memprobe would measure the pressure too, and its readings would move when the watch drops it.
        var memprobe = Source("Services/DebugServer.Memprobe.cs");
        Assert.True(memprobe.IndexOf("DebugMemoryPressure.HeldBytes > 0", StringComparison.Ordinal) is >= 0 and var held
            && held < memprobe.IndexOf("Interlocked.CompareExchange(ref _playtestBusy, 1, 0)", StringComparison.Ordinal));
    }

    private static bool TryParse(Dictionary<string, string> query) => DebugMemoryPressureRequest.TryParse(query, out _);

    private static string? Refusal(DebugMemoryPressureKind kind, int mib, ulong usage, bool gpuFresh) =>
        DebugMemoryPressurePlan.Refusal(new(kind, mib), usage, Limit, gpuFresh);

    private static string Source(string path) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "xbox-src", path));
}
