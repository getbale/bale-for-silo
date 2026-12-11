#if DEBUG_SERVER
namespace Bale.Xbox.Services;

/// <summary>
/// Whether the server's connection limits (speed reading, learned limit, automatic lowering) apply to the next playback
/// attempt. Memory only. Off from the first debug-port play until restart (owner, 2026-12-10: debugging runs without them, so
/// the server forces no transcode); on before that, so the viewer's own playback keeps them. `network-limits` decides instead.
/// </summary>
internal static class DebugNetworkLimits
{
    private static volatile string? _choice;
    private static volatile bool _debugging;

    internal static bool Ignored => _choice is { } choice ? choice == "off" : _debugging;

    internal static string Mode => Ignored ? "off" : "on";

    internal static void DebugPlayRequested() => _debugging = true;

    internal static bool TrySet(string? mode)
    {
        if (mode is not ("on" or "off" or "default")) return false;
        if (mode == "default") _debugging = false;
        _choice = mode == "default" ? null : mode;
        return true;
    }
}
#endif
