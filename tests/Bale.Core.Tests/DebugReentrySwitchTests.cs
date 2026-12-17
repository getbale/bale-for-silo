using Bale.Xbox.Services;

namespace Bale.Core.Tests;

public class DebugReentrySwitchTests
{
    [Fact]
    public void SwitchesStartAtProductionDefaultsAndCanBeChangedIndependently()
    {
        var switches = new DebugReentrySwitches();
        var names = DebugReentrySwitches.Names.Split('|');
        foreach (var name in names)
        {
            Assert.True(switches.Enabled(name));
            Assert.True(switches.TryApply(new Dictionary<string, string> { [name] = "off" }));
            Assert.False(switches.Enabled(name));
            Assert.All(names.Where(other => other != name), other => Assert.True(switches.Enabled(other)));
            Assert.True(switches.TryApply(new Dictionary<string, string> { [name] = "on" }));
        }
        Assert.False(switches.Enabled("unknown"));
    }

    [Fact]
    public void InvalidUpdatesAreAtomicAndResetRestoresAllDefaults()
    {
        var switches = new DebugReentrySwitches();
        Assert.True(switches.TryApply(new Dictionary<string, string> { ["fade"] = "off", ["residency"] = "off" }));
        var previous = switches.Describe();
        foreach (var invalid in new Dictionary<string, string>[]
        {
            new(), new() { ["fade"] = "on", ["bad"] = "off" }, new() { ["fade"] = "OFF" },
            new() { ["reset"] = "0" }, new() { ["reset"] = "1", ["fade"] = "off" },
        })
        {
            Assert.False(switches.TryApply(invalid));
            Assert.Equal(previous, switches.Describe());
        }
        Assert.True(switches.TryApply(new Dictionary<string, string> { ["reset"] = "1" }));
        Assert.Equal(new DebugReentrySwitches().Describe(), switches.Describe());
    }

    [Fact]
    public void SimultaneousIndependentUpdatesDoNotClobberEachOther()
    {
        var switches = new DebugReentrySwitches();
        Parallel.ForEach(DebugReentrySwitches.Names.Split('|'), name =>
            Assert.True(switches.TryApply(new Dictionary<string, string> { [name] = "off" })));
        Assert.All(DebugReentrySwitches.Names.Split('|'), name => Assert.False(switches.Enabled(name)));
    }
}
