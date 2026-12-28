using Bale.Core.Playback;
using Bale.Xbox.Services;
using static Bale.Core.Tests.FilmOpeningTestSupport;

namespace Bale.Core.Tests;

public sealed class DebugOutputDepthSwitchTests
{
    [Fact]
    public void DefaultsToDisplayAndRejectsInvalidModesWithoutChangingTheValue()
    {
        var previous = DebugOutputDepthSwitch.Mode;
        try
        {
            Assert.Equal("display", DebugOutputDepthSwitch.Mode);
            Assert.True(DebugOutputDepthSwitch.TrySet("source"));
            Assert.Equal("source", DebugOutputDepthSwitch.Mode);
            foreach (var invalid in new string?[] { null, "", "auto", "default", "bgra", "DISPLAY", " source", "source " })
            {
                Assert.False(DebugOutputDepthSwitch.TrySet(invalid));
                Assert.Equal("source", DebugOutputDepthSwitch.Mode);
            }
            Assert.True(DebugOutputDepthSwitch.TrySet("display"));
            Assert.Equal("display", DebugOutputDepthSwitch.Mode);
        }
        finally { DebugOutputDepthSwitch.TrySet(previous); }
    }

    [Fact]
    public void EngineTargetOverrideIsAppliedAfterTheOutputDepthPolicy()
    {
        // A 10-bit film on an 8-bit display: the ceiling decides the stage's depth as well, the engine's target only its own.
        var (depth, target) = (DebugOutputDepthSwitch.Mode, DebugEngineTargetSwitch.Mode);
        FullFilmOpening Film(DebugFfmpegInputTuning? tuning) => Open(tuning, "hevc hdr10 4k");
        try
        {
            Assert.Equal((0u, "8"), (Film(new()).Engine.Code, Option(Film(new()), "bale_tonemap_output_depth")));
            Assert.True(DebugOutputDepthSwitch.TrySet("source"));
            Assert.Equal((2u, null), (Film(new()).Engine.Code, Option(Film(new()), "bale_tonemap_output_depth")));
            Assert.True(DebugOutputDepthSwitch.TrySet("display") && DebugEngineTargetSwitch.TrySet("fp16"));
            Assert.Equal((1u, "8"), (Film(new()).Engine.Code, Option(Film(new()), "bale_tonemap_output_depth")));
            Assert.StartsWith("player: engine output=fp16 (debug engine-target) frames=nv12 display=24bpp", Film(new()).Engine.Lines[^1]);
            // Neither reaches a release build's film.
            Assert.True(DebugOutputDepthSwitch.TrySet("source"));
            Assert.Equal((0u, "8"), (Film(null).Engine.Code, Option(Film(null), "bale_tonemap_output_depth")));
        }
        finally
        {
            DebugOutputDepthSwitch.TrySet(depth);
            DebugEngineTargetSwitch.TrySet(target);
        }
        var server = Read("DebugServer.cs.txt");
        Assert.Contains("case (\"GET\", \"/output-depth\"):", server);
        Assert.Contains("case (\"POST\", \"/output-depth\"):", server);
        Assert.Contains("query.Count != 1 || !DebugOutputDepthSwitch.TrySet(query.GetValueOrDefault(\"mode\"))", server);
        Assert.Contains("output-depth={DebugOutputDepthSwitch.Mode}", server);
    }

    private static string Read(string file) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, file));
}
