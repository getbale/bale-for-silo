using System.Globalization;
using Bale.Xbox.Services;

namespace Bale.Core.Tests;

public sealed class DebugMemorySplitTests
{
    private const ulong MiB = 1024 * 1024;
    private const string VideoScope = " (Bale/fork GPU, swap-chain estimate)";
    private const string OtherScope = " (UI framework, system decode/MF, driver, uncounted)";

    [Fact]
    public void CountedComponentsAndTheirResidualAddUp()
    {
        Assert.Equal("Memory split: total 508 MiB = video 210" + VideoScope + " + FFmpeg n/a + Rust 24 (core 3, gpu 9, rav1g 12)"
            + " + .NET 25 + artwork ~40 + other 209" + OtherScope,
            DebugMemorySplit.Describe(508 * MiB, 210 * MiB, 3 * MiB, 9 * MiB, 12 * MiB, 25 * MiB, 40 * MiB));
    }

    [Fact]
    public void FfmpegHeapIsCountedOutOfOther()
    {
        Assert.Equal("Memory split: total 508 MiB = video 210" + VideoScope + " + FFmpeg 38 + Rust 24 (core 3, gpu 9, rav1g 12)"
            + " + .NET 25 + artwork ~40 + other 171" + OtherScope,
            DebugMemorySplit.Describe(508 * MiB, 210 * MiB, 3 * MiB, 9 * MiB, 12 * MiB, 25 * MiB, 40 * MiB, 38 * MiB));
        Assert.Contains("FFmpeg <0.1", DebugMemorySplit.Describe(10 * MiB, 0, 0, 0, 0, 0, 0, 1000));
    }

    [Fact]
    public void MissingCountersStayInOtherAndNeverBecomeZero()
    {
        Assert.Equal("Memory split: total 508 MiB = video 210" + VideoScope + " + FFmpeg n/a + Rust 12 counted (core 3, gpu 9, rav1g n/a)"
            + " + .NET 25 + artwork ~40 + other 221" + OtherScope,
            DebugMemorySplit.Describe(508 * MiB, 210 * MiB, 3 * MiB, 9 * MiB, null, 25 * MiB, 40 * MiB));
        Assert.Equal("Memory split: total 100 MiB = video n/a" + VideoScope + " + FFmpeg n/a + Rust n/a (core n/a, gpu n/a, rav1g n/a)"
            + " + .NET 25 + artwork n/a + other 75" + OtherScope,
            DebugMemorySplit.Describe(100 * MiB, null, null, null, null, 25 * MiB, null));
        Assert.Contains("other n/a", DebugMemorySplit.Describe(null, 0, 0, 0, 0, 0, 0));
        Assert.Contains("Rust 0 (core 0, gpu 0, rav1g 0)", DebugMemorySplit.Describe(0, 0, 0, 0, 0, 0, 0));
    }

    [Fact]
    public void DisplayRoundingKeepsTheSumAndIgnoresCurrentCulture()
    {
        var previous = CultureInfo.CurrentCulture;
        try
        {
            CultureInfo.CurrentCulture = CultureInfo.GetCultureInfo("fr-FR");
            Assert.Equal("Memory split: total 10.1 MiB = video 2" + VideoScope + " + FFmpeg n/a + Rust 0.2 (core 0.1, gpu 0.1, rav1g 0.1)"
                + " + .NET 1.1 + artwork ~1.1 + other 5.7" + OtherScope,
                DebugMemorySplit.Describe(10 * MiB + 60_000, 2 * MiB + 40_000, 64_000, 64_000, 64_000,
                    MiB + 64_000, MiB + 64_000));
        }
        finally { CultureInfo.CurrentCulture = previous; }
    }

    [Fact]
    public void OvercountClampsOtherAndFlagsTheExcessWithoutOverflow()
    {
        var overcount = DebugMemorySplit.Describe(MiB, 2 * MiB, 0, 0, 0, 0, 0);
        Assert.Contains("other 0 ", overcount);
        Assert.Contains("counted parts exceed total by 1 MiB", overcount);
        var huge = DebugMemorySplit.Describe(ulong.MaxValue, ulong.MaxValue, ulong.MaxValue,
            ulong.MaxValue, ulong.MaxValue, ulong.MaxValue, ulong.MaxValue);
        Assert.Contains("other 0 ", huge);
        Assert.Contains("counted parts exceed total", huge);
        Assert.DoesNotContain("other -", huge);
        Assert.DoesNotContain("exceed", DebugMemorySplit.Describe(MiB, MiB, 0, 0, 0, 0, 0));
        Assert.DoesNotContain("exceed", DebugMemorySplit.Describe(null, MiB, 0, 0, 0, 0, 0));
        Assert.Contains("counted parts exceed total by <0.1 MiB", DebugMemorySplit.Describe(MiB, MiB + 1, 0, 0, 0, 0, 0));
        var firstConsoleReading = DebugMemorySplit.Describe((ulong)(284.6m * MiB), 0, 0, 0, null,
            (ulong)(27.6m * MiB), (ulong)(258.9m * MiB));
        Assert.Contains("other 0 ", firstConsoleReading);
        Assert.Contains("counted parts exceed total by 1.9 MiB", firstConsoleReading);
    }

    [Fact]
    public void SmallLiveRustHeapsNeverDisplayAsZeroAndExactBytesRemainAvailable()
    {
        var line = DebugMemorySplit.Describe(100 * MiB, 0, 1, 4096, null, 25 * MiB, 0);
        Assert.Contains("Rust <0.1 counted (core <0.1, gpu <0.1, rav1g n/a)", line);
        Assert.Contains("other 75 ", line);
        Assert.Equal("Rust heap requested bytes: core 1, gpu 4096, rav1g n/a"
            + " (live Rust allocations; COM/D3D/MF and allocator overhead excluded)", DebugRustMemory.Describe(1, 4096, null));
        Assert.Contains("core 0, gpu 0, rav1g n/a", DebugRustMemory.Describe(0, 0, null));
        // Each small heap rounds down, but their combined size rounds up: sum bytes before rounding Rust.
        Assert.Contains("Rust 0.1 (core <0.1, gpu <0.1, rav1g <0.1)",
            DebugMemorySplit.Describe(MiB, 0, 40_000, 40_000, 40_000, 0, 0));
    }

    [Fact]
    public void NativeCountersAcceptZeroAndMissingOrOlderLibrariesAreUnavailable()
    {
        Assert.Equal(0ul, DebugRustMemory.Read(() => 0));
        Assert.Equal(123ul, DebugRustMemory.Read(() => 123));
        Assert.Null(DebugRustMemory.Read(() => throw new DllNotFoundException()));
        Assert.Null(DebugRustMemory.Read(() => throw new EntryPointNotFoundException()));
        Assert.Null(DebugRustMemory.Read(() => throw new BadImageFormatException()));
        Assert.True(DebugRustMemory.CoreBytes() is not null,
            "Build native/bale-core with --release --locked --features debug-probes before running the .NET tests.");
    }

    [Fact]
    public void SplitReusesTheLedgerSnapshotAndNeverDispatchesMemIntoASuspendedUi()
    {
        static string Source(string path) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "xbox-src", "Services", path));
        var memory = Source("DebugServer.Memory.cs");
        Assert.Contains("DebugGpuMemory.Describe(out var videoBytes)", memory);
        Assert.Contains("var coreBytes = DebugRustMemory.CoreBytes();", memory);
        Assert.Contains("var gpuBytes = DebugRustMemory.GpuBytes();", memory);
        Assert.Contains("DebugMemorySplit.Describe(total, videoBytes, coreBytes, gpuBytes,", memory);
        Assert.Contains("DebugRustMemory.Describe(coreBytes, gpuBytes, rav1g: null)", memory);
        Assert.Contains("rav1g: null", memory);
        Assert.Contains("info.TotalCommittedBytes", memory);
        Assert.Contains("artwork: null", memory);
        Assert.DoesNotContain("OnUi", memory);
        Assert.Contains("countedBytes = total;", Source("DebugGpuMemory.cs"));
    }
}
