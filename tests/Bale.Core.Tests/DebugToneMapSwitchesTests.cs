using Bale.Xbox.Services;

namespace Bale.Core.Tests;

public sealed class DebugToneMapSwitchesTests
{
    [Theory]
    [InlineData(0, 0, true)]
    [InlineData(1920, 1080, true)]
    [InlineData(1921, 1080, false)]
    [InlineData(1920, 0, false)]
    [InlineData(8000, 4000, false)]
    public void OutputSizeIsEvenAndBounded(int width, int height, bool valid)
        => Assert.Equal(valid, DebugToneMapSwitches.ValidOutputSize(width, height));

    [Theory]
    [InlineData("", true)]
    [InlineData("nostate", true)]
    [InlineData("gammachroma", true)]
    [InlineData("gammachroma,nostate", true)]
    [InlineData("noselftest,nostate,gammachroma", true)]
    [InlineData("fixedpeak", true)]
    [InlineData("gammachroma,fixedpeak", true)]
    [InlineData("noselftest,nostate,gammachroma,fixedpeak", true)]
    [InlineData("bilinearchroma", true)]
    [InlineData("gammachroma,bilinearchroma,fixedpeak,nostate", true)]
    [InlineData("noselftest,nostate,gammachroma,fixedpeak,bilinearchroma", true)]
    [InlineData("bayerdither", true)]
    [InlineData("bayerdither,nostate", true)]
    [InlineData("pixelstage", true)]
    [InlineData("noselftest,nostate,gammachroma,fixedpeak,bilinearchroma,bayerdither,pixelstage", true)]
    [InlineData("bilinear", false)]
    [InlineData("pixel", false)]
    [InlineData("bayer", false)]
    [InlineData("dither=bayer", false)]
    [InlineData("BayerDither", false)]
    // Retired 2026-11-26 when R2 became the default.
    [InlineData("r2dither", false)]
    [InlineData("r2dither,bayerdither", false)]
    // Retired 2026-12-23: the stage no longer has a path that evaluates the source once per plane.
    [InlineData("nostaged", false)]
    [InlineData("gammachroma,other", false)]
    [InlineData("FixedPeak", false)]
    [InlineData("GammaChroma", false)]
    public void ToneMapSwitchesAcceptOnlyKnownWords(string flags, bool valid)
        => Assert.Equal(valid, DebugToneMapSwitches.Valid(flags));

    [Fact]
    public void TheDebugScriptOffersExactlyTheAppsToneMapWords()
    {
        // bale-debug.sh checks the words before the app does, and its help lists them: both follow the app's list
        // (bayerdither replaced r2dither on 2026-11-26, when R2 became the stage's default dither).
        var script = Read("bale-debug.sh");
        Assert.Contains($"words='{DebugToneMapSwitches.Words.Replace(',', '|')}'", script);
        Assert.Contains($"#   scripts/bale-debug.sh tonemap-debug [{DebugToneMapSwitches.Words}]  ", script);
        Assert.Contains("bayerdither", DebugToneMapSwitches.Words);
        Assert.DoesNotContain("r2dither", script);
        Assert.DoesNotContain("nostaged", script);
    }

    private static string Read(string file) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, file));
}

public sealed class DebugToneMapBenchTests
{
    [Theory]
    [InlineData(0u, false)]
    [InlineData(1u, true)]
    [InlineData(60u, true)]
    [InlineData(240u, true)]
    [InlineData(241u, false)]
    public void FramesStayWithinBaleGpusBound(uint frames, bool valid)
        => Assert.Equal(valid, DebugToneMapBench.ValidFrames(frames));

    [Fact]
    public void BenchRunsOnlyOutsideThePlayerWithStageTimingOffAndIsInTheDebugScript()
    {
        var server = Read("DebugServer.cs.txt");
        var route = server[server.IndexOf("case (\"POST\", \"/tonemap-bench\")", StringComparison.Ordinal)..];
        route = route[..route.IndexOf("            default:", StringComparison.Ordinal)];
        Assert.Contains("PagesWindow.Player is not null", route);
        Assert.Contains("if (DebugStageGpuTiming.Enabled) return (\"409 Conflict\"", route);
        Assert.Contains("await Task.Run(() => DebugToneMapBench.Run(benchFrames))", route);
        var script = Read("bale-debug.sh");
        Assert.Contains("#   scripts/bale-debug.sh tonemap-bench [N]", script);
        Assert.Contains("\"$BASE/tonemap-bench?frames=${2:-60}\"", script);
        Assert.StartsWith("#if DEBUG_SERVER", Read("DebugToneMapBench.cs.txt"));
    }

    private static string Read(string file) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, file));
}
