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
        foreach (var file in new[] { "DebugPacketSourceSwitch.cs.txt", "PacketSourceLibrary.cs.txt", "PlayerPage.PacketSource.cs.txt" })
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

    [Fact]
    public void ThePlayerUsesItOnlyInDebugBuildsAndFallsBackToItsOwnReader()
    {
        foreach (var (file, markers) in new (string, string[])[]
        {
            ("PlayerPage.cs.txt", ["public bool PacketSource { get; } = DebugPacketSourceSwitch.Enabled;"]),
            ("PlayerPage.HudStats.cs.txt", ["is PacketSourceStream packets"]),
            ("PlayerPage.Media.cs.txt", ["await TryOpenPacketSourceAsync(attempt, media, transport, playerStart)",
                "(media.Progressive as PacketSourceStream)?.Hold()", "catch (Exception ex) when (media.Progressive is PacketSourceStream",
                "is PacketSourceStream { ContentFailed: true }"]),
        })
        {
            var source = Read(file);
            foreach (var marker in markers)
            {
                var index = source.IndexOf(marker, StringComparison.Ordinal);
                Assert.True(index >= 0, marker);
                Assert.True(source.LastIndexOf("#if DEBUG_SERVER", index, StringComparison.Ordinal)
                    > source.LastIndexOf("#endif", index, StringComparison.Ordinal), marker);
            }
        }
        var open = Read("PlayerPage.PacketSource.cs.txt");
        // Off, or refused once: nothing of the library is touched.
        Assert.True(open.IndexOf("if (!attempt.PacketSource || attempt.PacketSourceRefused) return false;", StringComparison.Ordinal)
            < open.IndexOf("PacketSourceLibrary.Api", StringComparison.Ordinal));
    }

    private static string Read(string file) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, file));
}
