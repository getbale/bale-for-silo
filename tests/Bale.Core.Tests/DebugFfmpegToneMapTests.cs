using System.Text.Json;
using System.Xml.Linq;
using Bale.Xbox.Services;
using static Bale.Core.Tests.FilmOpeningTestSupport;

namespace Bale.Core.Tests;

public sealed class DebugFfmpegToneMapTests
{
    [Theory]
    [InlineData("off", 0, "0")]
    [InlineData("bt2390", 1, "1")]
    [InlineData("hable", 2, "2")]
    public void SupportedWrapperMapsCapturedTuningToTheExpectedOption(string value, int expected, string code)
    {
        var current = new DebugFfmpegInputTuning(ReadAhead: true);
        // Reverse key order: validation must use the complete immutable tuning.
        var options = new Dictionary<string, string> { ["tonemap"] = value, ["decoder"] = "auto" };
        Assert.True(DebugFfmpegInputTuning.TryUpdate(current, options, "2.1.0-bale.25", out var tuning, out var error));
        Assert.Null(error);
        Assert.Equal((DebugToneMap)expected, tuning.ToneMap);
        Assert.Equal(value, tuning.ToneMapOverride);
        Assert.Null(current.ToneMap);
        Assert.True(tuning.ReadAhead);
        Assert.Contains("tonemap=" + value, tuning.Description);
        Assert.Equal(code, Option(Open(tuning, "hevc 1080p"), "bale_tonemap"));
        Assert.True(DebugFfmpegInputTuning.TryUpdate(tuning, new Dictionary<string, string> { ["prio"] = "1" },
            "2.1.0-bale.26", out var next, out _));
        Assert.Equal((DebugToneMap)expected, next.ToneMap);
        Assert.True(DebugFfmpegInputTuning.TryUpdate(next, new Dictionary<string, string> { ["tonemap"] = "default" },
            "2.1.0-bale.25", out var cleared, out _));
        Assert.Null(cleared.ToneMap);
        Assert.DoesNotContain("tonemap=", cleared.Description);
        Assert.Null(Option(Open(cleared, "hevc 1080p"), "bale_tonemap")); // Unset tuning leaves the route's own choice.
    }

    [Theory]
    [InlineData("system")]
    [InlineData("software")]
    [InlineData("default")]
    public void SettingOrKeepingAToneMapRequiresAutoAndRejectsTheEntireUpdate(string decoder)
    {
        var current = new DebugFfmpegInputTuning(ReadAhead: true, Decoder: DebugFfmpegDecoder.Auto, ToneMap: DebugToneMap.Bt2390);
        Assert.False(DebugFfmpegInputTuning.TryUpdate(current,
            new Dictionary<string, string> { ["decoder"] = decoder, ["buffer"] = "1500" },
            "2.1.0-bale.25", out var next, out var error));
        Assert.Same(current, next);
        Assert.Contains("requires decoder=auto in the same tuning", error);
        Assert.False(DebugFfmpegInputTuning.TryUpdate(new(), new Dictionary<string, string> { ["tonemap"] = "off" },
            "2.1.0-bale.25", out _, out error));
        Assert.Contains("requires decoder=auto", error);
        Assert.True(DebugFfmpegInputTuning.TryUpdate(current,
            new Dictionary<string, string> { ["tonemap"] = "default", ["decoder"] = decoder },
            "2.1.0-bale.25", out var cleared, out _));
        Assert.Null(cleared.ToneMap);
    }

    [Theory]
    [InlineData("2.1.0-bale.23", false)]
    [InlineData("2.1.0-bale.24", false)]
    [InlineData("2.1.0-bale.25", true)]
    [InlineData("2.1.0-bale.26", true)]
    [InlineData("2.1.0-bale.100", true)]
    [InlineData("2.1.0-bale.25-beta", false)]
    [InlineData("2.1.0", false)]
    [InlineData("", false)]
    public void OnlyReleasedForkRevisionsAtOrAfter25AreEnabled(string version, bool supported)
        => Assert.Equal(supported, DebugFfmpegToneMap.Supported(version));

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

    [Theory]
    [InlineData("off")]
    [InlineData("bt2390")]
    [InlineData("hable")]
    public void OlderWrappersRejectEvenOffWithoutChangingTuning(string value)
    {
        var current = new DebugFfmpegInputTuning(ReadAhead: true);
        var update = new Dictionary<string, string> { ["decoder"] = "auto", ["tonemap"] = value, ["buffer"] = "1500" };
        Assert.False(DebugFfmpegInputTuning.TryUpdate(current, update, "2.1.0-bale.24", out var next, out var error));
        Assert.Same(current, next);
        Assert.Contains("2.1.0-bale.25", error);
        Assert.True(DebugFfmpegInputTuning.TryUpdate(current,
            new Dictionary<string, string> { ["tonemap"] = "default" }, "2.1.0-bale.24", out _, out _));
    }

    [Theory]
    [InlineData("BT2390")]
    [InlineData("1")]
    [InlineData("on")]
    [InlineData("")]
    [InlineData("hable ")]
    public void InvalidToneMapValuesDoNotChangeTheTuning(string value)
    {
        var current = new DebugFfmpegInputTuning(Decoder: DebugFfmpegDecoder.Auto);
        Assert.False(DebugFfmpegInputTuning.TryUpdate(current, new Dictionary<string, string> { ["tonemap"] = value },
            "2.1.0-bale.25", out var next, out _));
        Assert.Same(current, next);
    }

    [Fact]
    public void BuiltGateUsesTheActualPackagePinAndDefaultNonToneMapRoutesLeaveItUnset()
    {
        var package = XDocument.Parse(Read("Bale.Xbox.csproj.txt")).Descendants("PackageReference")
            .Single(p => p.Attribute("Include")!.Value == "FFmpegInteropX.UWP.Lib").Attribute("Version")!.Value.Trim('[', ']');
        using var pin = JsonDocument.Parse(Read("ffmpeginteropx-wrapper.json"));
        Assert.Equal(FfmpegWrapperVersion.Value, pin.RootElement.GetProperty("version").GetString());
        Assert.Equal(FfmpegWrapperVersion.Value, package);
        var tuning = new DebugFfmpegInputTuning(Decoder: DebugFfmpegDecoder.Auto, ToneMap: DebugToneMap.Bt2390);
        Assert.Equal("1", Option(Open(tuning, "hevc 1080p"), "bale_tonemap"));
        Assert.Null(Option(Open(film: "hevc 1080p"), "bale_tonemap"));
        Assert.Contains("(\"FFmpeg tone map override\", tuning?.ToneMapOverride ?? \"unavailable\")", Read("PlayerPage.Stats.cs.txt"));
        Assert.Contains("tuning.DecoderOverride, tuning.ToneMapOverride,", Read("PlayerPage.Media.cs.txt"));
        Assert.Contains("tuningError + \"\\n\"", Read("DebugServer.cs.txt"));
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
        route = route[..route.IndexOf("case (", 10, StringComparison.Ordinal)];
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
