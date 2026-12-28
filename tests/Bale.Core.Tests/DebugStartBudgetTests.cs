using Bale.Xbox.Services;

namespace Bale.Core.Tests;

/// <summary>The debug server's switches for the start budget (native/bale-app/src/player_flow has the rule).</summary>
[Collection(nameof(DebugStartBudget))]
public class DebugStartBudgetTests
{
    private static string Read(string name) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, name)).ReplaceLineEndings("\n");

    [Fact]
    public void TheDebugSwitchesAreValidatedAndTheHangIsOneShot()
    {
        try
        {
            Assert.Equal(45_000, DebugStartBudget.BudgetMs);
            Assert.True(DebugStartBudget.TrySetBudget("5"));
            Assert.Equal(5_000, DebugStartBudget.BudgetMs);
            Assert.False(DebugStartBudget.TrySetBudget("0"));
            Assert.False(DebugStartBudget.TrySetBudget("121"));
            Assert.False(DebugStartBudget.TrySetBudget("-1"));
            Assert.False(DebugStartBudget.TrySetBudget(null));
            Assert.Equal(5_000, DebugStartBudget.BudgetMs);
            Assert.Contains("start-budget=5s hang=none", DebugStartBudget.Describe());

            Assert.False(DebugStartBudget.TrySetHang("forever"));
            Assert.True(DebugStartBudget.TrySetHang("open"));
            Assert.Equal("open", DebugStartBudget.TakeHang());
            Assert.Null(DebugStartBudget.TakeHang());
            Assert.True(DebugStartBudget.TrySetHang("ready"));
            Assert.True(DebugStartBudget.TrySetHang("none"));
            Assert.Null(DebugStartBudget.TakeHang());
        }
        finally
        {
            DebugStartBudget.TrySetBudget("default");
            DebugStartBudget.TrySetHang("none");
        }
        Assert.Contains("start-budget=45s (default) hang=none", DebugStartBudget.Describe());
    }

    [Fact]
    public void TheDebugRouteAndScriptMatch()
    {
        var server = Read("DebugServer.cs.txt");
        Assert.Contains("case (\"GET\", \"/start-budget\"):", server);
        Assert.Contains("case (\"POST\", \"/start-budget\"):", server);
        Assert.Contains("/start-budget", DebugRoutes.KeysOnce);
        Assert.Contains("GET /start-budget, POST /start-budget?seconds={1..120|default}&hang={none|open|ready}", DebugRoutes.All);
        var script = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "bale-debug.sh"));
        Assert.Contains("start-budget)", script);
        Assert.Contains("seconds=([0-9]+|default)|hang=(none|open|ready)", script);
    }
}

[CollectionDefinition(nameof(DebugStartBudget), DisableParallelization = true)]
public sealed class DebugStartBudgetCollection;
