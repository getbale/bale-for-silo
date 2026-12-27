using Bale.Core.Native;

namespace Bale.Core.Tests;

/// <summary>What the list says, native/bale-core/src/app_storage/tests.rs proves. Here: that the debug server gets it.</summary>
public class DebugStorageTests
{
    [Fact]
    public void TheListComesFromRust()
    {
        var list = DebugStorage.List();
        Assert.StartsWith("settings: ", list);
        Assert.Contains("\nvault: ", list);
        Assert.EndsWith("\n", list);
    }
}
