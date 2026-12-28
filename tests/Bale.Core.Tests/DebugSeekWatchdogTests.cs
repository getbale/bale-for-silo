using Bale.Xbox.Services;

namespace Bale.Core.Tests;

/// <summary>The debug server's switches for the seek watchdog (native/bale-app/src/player_flow has the rule).</summary>
[Collection(nameof(DebugSeekWatchdog))]
public class DebugSeekWatchdogTests
{
    private static string Read(string name) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, name)).ReplaceLineEndings("\n");

    [Fact]
    public void TheDebugSwitchesAreValidatedAndTheHangIsOneShot()
    {
        try
        {
            Assert.Equal(15_000, DebugSeekWatchdog.BudgetMs);
            Assert.Contains("seek-watchdog=15s (default) hang=none", DebugSeekWatchdog.Describe());
            Assert.True(DebugSeekWatchdog.TrySetBudget("5"));
            Assert.Equal(5_000, DebugSeekWatchdog.BudgetMs);
            Assert.False(DebugSeekWatchdog.TrySetBudget("0"));
            Assert.False(DebugSeekWatchdog.TrySetBudget("121"));
            Assert.False(DebugSeekWatchdog.TrySetBudget("-1"));
            Assert.False(DebugSeekWatchdog.TrySetBudget(null));
            Assert.Equal(5_000, DebugSeekWatchdog.BudgetMs);

            Assert.False(DebugSeekWatchdog.TrySetHang("always"));
            Assert.False(DebugSeekWatchdog.TakeHang());
            Assert.True(DebugSeekWatchdog.TrySetHang("once"));
            Assert.Contains("seek-watchdog=5s hang=once", DebugSeekWatchdog.Describe());
            Assert.True(DebugSeekWatchdog.TakeHang());
            Assert.False(DebugSeekWatchdog.TakeHang());
            Assert.True(DebugSeekWatchdog.TrySetHang("once"));
            Assert.True(DebugSeekWatchdog.TrySetHang("none"));
            Assert.False(DebugSeekWatchdog.TakeHang());
        }
        finally
        {
            DebugSeekWatchdog.TrySetBudget("default");
            DebugSeekWatchdog.TrySetHang("none");
        }
        Assert.Contains("seek-watchdog=15s (default) hang=none", DebugSeekWatchdog.Describe());
    }

    [Fact]
    public void TheDebugRouteAndScriptMatch()
    {
        var server = Read("DebugServer.cs.txt");
        Assert.Contains("case (\"GET\", \"/seek-watchdog\"):", server);
        Assert.Contains("case (\"POST\", \"/seek-watchdog\"):", server);
        Assert.Contains("\"/start-budget\" or \"/seek-watchdog\" or", server);
        Assert.Contains("GET /seek-watchdog, POST /seek-watchdog?seconds={1..120|default}&hang={none|once}", server);
        var script = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "bale-debug.sh"));
        Assert.Contains("seek-watchdog)", script);
        Assert.Contains("seconds=([0-9]+|default)|hang=(none|once)", script);
    }
}

[CollectionDefinition(nameof(DebugSeekWatchdog), DisableParallelization = true)]
public sealed class DebugSeekWatchdogCollection;
