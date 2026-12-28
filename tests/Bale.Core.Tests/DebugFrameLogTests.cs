namespace Bale.Core.Tests;

/// <summary>The lines themselves are Rust's: native/bale-app/src/film_measures/frame_log.rs.</summary>
public sealed class DebugFrameLogTests
{
    [Fact]
    public void XboxLogsReadsBothFiles()
    {
        var script = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "xbox-logs.sh"));
        Assert.Contains("[[ \"$FILE\" == bale.log || \"$FILE\" == bale.1.log ]]", script);
        Assert.Contains("--data-urlencode \"filename=$FILE\"", script);
    }
}
