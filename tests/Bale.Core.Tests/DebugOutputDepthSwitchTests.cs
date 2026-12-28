using Bale.Core.Playback;
using Bale.Xbox.Services;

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
    public void BothSwitchesAreToldToTheNextFilm()
    {
        // What a film makes of the two: native/bale-core/src/recorded_rules.rs.
        var (depth, target) = (DebugOutputDepthSwitch.Mode, DebugEngineTargetSwitch.Mode);
        try
        {
            Assert.True(DebugOutputDepthSwitch.TrySet("source") && DebugEngineTargetSwitch.TrySet("fp16"));
            var written = DebugFfmpegInputTuningTests.Written(new());
            Assert.Equal("source", written["output_depth"]!.GetValue<string>());
            Assert.Equal("""{"code":1,"name":"fp16"}""", written["engine_target"]!.ToJsonString());
            Assert.True(DebugEngineTargetSwitch.TrySet("auto"));
            Assert.False(DebugFfmpegInputTuningTests.Written(new()).ContainsKey("engine_target"));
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
