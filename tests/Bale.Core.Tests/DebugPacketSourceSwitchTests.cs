using Bale.Xbox.Services;
using Xunit;

namespace Bale.Core.Tests;

public class DebugPacketSourceSwitchTests
{
    [Fact]
    public void OffUntilSwitchedOnAndRejectsUnknownModes()
    {
        Assert.False(DebugPacketSourceSwitch.Enabled);
        try
        {
            Assert.True(DebugPacketSourceSwitch.TrySet("on"));
            foreach (var invalid in new[] { null, "", "On", "auto" })
            {
                Assert.False(DebugPacketSourceSwitch.TrySet(invalid));
                Assert.True(DebugPacketSourceSwitch.Enabled);
            }
        }
        finally { Assert.True(DebugPacketSourceSwitch.TrySet("off")); }
        Assert.False(DebugPacketSourceSwitch.Enabled);
    }

    [Fact]
    public void CompiledOutWithoutDebugServerAndTheLibraryIsNeverFreed()
    {
        foreach (var file in new[] { "DebugPacketSourceSwitch.cs.txt", "PacketSourceLibrary.cs.txt" })
        {
            var source = Read(file);
            Assert.StartsWith("#if DEBUG_SERVER\n", source);
            Assert.EndsWith("#endif\n", source);
        }
        Assert.DoesNotContain("FreeLibrary", Read("PacketSourceLibrary.cs.txt"));
        // Nothing packages the library.
        Assert.DoesNotContain("packet_source", Read("Bale.Xbox.csproj.txt"));
        var server = Read("DebugServer.cs.txt");
        Assert.Contains("query.Count != 1 || !DebugPacketSourceSwitch.TrySet(packetSource)", server);
        var duplicateGuard = server.Split('\n').Single(line => line.Contains("duplicateQueryKeys && path is", StringComparison.Ordinal));
        Assert.Contains("\"/packet-source\"", duplicateGuard);
        Assert.Contains("\"$BASE/packet-source\" --data-urlencode \"mode=$2\"", Read("bale-debug.sh"));
    }

    private static string Read(string file) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, file));
}
