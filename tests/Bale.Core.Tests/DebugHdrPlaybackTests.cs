using Bale.Core.Api.Models;
using Bale.Core.Detail;
using Bale.Core.Playback;
using Bale.Xbox.Services;

namespace Bale.Core.Tests;

public class DebugHdrPlaybackTests
{
    [Fact]
    public void ModeIsMemoryOnlyAndDefaultsToOff()
    {
        var previous = DebugHdrPlayback.Mode;
        try
        {
            foreach (var mode in new[] { "pretend", "off" })
            {
                Assert.True(DebugHdrPlayback.TrySet(mode));
                Assert.Equal(mode, DebugHdrPlayback.Mode);
                Assert.Equal(mode == "pretend", DebugHdrPlayback.Pretend);
            }
            foreach (var invalid in new string?[] { null, "", "status", "on", "Pretend", " pretend" })
            {
                Assert.False(DebugHdrPlayback.TrySet(invalid));
                Assert.Equal("off", DebugHdrPlayback.Mode);
            }
        }
        finally { DebugHdrPlayback.TrySet(previous); }
        var source = Read("DebugHdrPlayback.cs.txt");
        Assert.StartsWith("#if DEBUG_SERVER", source);
        Assert.Contains("private static string _mode = \"off\"", source);
        Assert.DoesNotContain("Settings", source);
        Assert.DoesNotContain("Storage", source);
    }

    [Fact]
    public void TheDebugServerSetsItAndSaysWhatTheFilmGets()
    {
        var server = Read("DebugServer.cs.txt");
        Assert.Contains("case (\"GET\", \"/hdr\")", server);
        Assert.Contains("case (\"POST\", \"/hdr\")", server);
        Assert.Contains("Append(player.DebugHdrOutput)", server);
    }

    private static string Read(string file) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, file));
}
