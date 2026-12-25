#if DEBUG_SERVER
namespace Bale.Xbox.Services;

/// <summary>
/// bale-debug.sh packet-source: whether an HLS mount may open through huitzil_packet_source.dll
/// (<see cref="PacketSourceLibrary"/>). Off by default, memory-only, captured once per attempt, absent in production.
/// </summary>
internal static class DebugPacketSourceSwitch
{
    private static int _enabled;

    internal static bool Enabled => Volatile.Read(ref _enabled) != 0;

    internal static bool TrySet(string? mode)
    {
        if (mode is not ("on" or "off")) return false;
        Interlocked.Exchange(ref _enabled, mode == "on" ? 1 : 0);
        return true;
    }
}
#endif
