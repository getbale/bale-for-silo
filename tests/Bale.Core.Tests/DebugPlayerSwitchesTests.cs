namespace Bale.Core.Tests;

/// <summary>
/// What scripts/bale-debug.sh sends for the player's commands and switches. What becomes of it is Rust's
/// (native/bale-app/src/debug_server/tests/player.rs).
/// </summary>
public class DebugPlayerSwitchesTests
{
    private static string Read(string name) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, name)).ReplaceLineEndings("\n");

    [Theory]
    [InlineData("start-budget", "none|open|ready")]
    [InlineData("seek-watchdog", "none|once")]
    public void TheScriptAsksForTheLimitsAsTheServerTakesThem(string command, string hangs)
    {
        Assert.Contains("/" + command, DebugRoutes.KeysOnce);
        Assert.Contains($"GET /{command}, POST /{command}?seconds={{1..120|default}}&hang={{{hangs}}}", DebugRoutes.All);
        var script = Read("bale-debug.sh");
        Assert.Contains(command + ")", script);
        Assert.Contains($"seconds=([0-9]+|default)|hang=({hangs})", script);
    }

    [Theory]
    [InlineData("delivery")]
    [InlineData("packet-source")]
    public void TheScriptSetsAModeByItsName(string command)
    {
        Assert.Contains("/" + command, DebugRoutes.KeysOnce);
        Assert.Contains($"\"$BASE/{command}\" --data-urlencode \"mode=$2\"", Read("bale-debug.sh"));
    }

    [Fact]
    public void TheScriptNamesEveryDelivery() =>
        Assert.Contains("scripts/bale-debug.sh delivery [hls|hls-h264|progressive|auto]", Read("bale-debug.sh"));

    /// <summary>No build packages the library that <c>packet-source</c> switches to.</summary>
    [Fact]
    public void ThePacketLibraryIsNotPackaged() => Assert.DoesNotContain("packet_source", Read("Bale.Xbox.csproj.txt"));

    /// <summary>CI's development MSIX is a Release build with BaleDebugServer=true; a shipping one has none of it.</summary>
    [Fact]
    public void OnlyABuildThatAsksForItHasTheDebugServer() =>
        Assert.Contains("<DefineConstants Condition=\"'$(BaleDebugServer)' == 'true'\">$(DefineConstants);DEBUG_SERVER</DefineConstants>",
            Read("Bale.Xbox.csproj.txt"));
}
