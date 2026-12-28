#if DEBUG_SERVER
namespace Bale.Xbox.Services;

/// <summary>Memory-only SDR tone-mapping comparison; capture before planning, never in production.</summary>
internal static class DebugHdrPlayback
{
    private static string _mode = "off";

    internal static string Mode => Volatile.Read(ref _mode);
    internal static bool Pretend => Mode == "pretend";

    internal static bool TrySet(string? mode)
    {
        if (mode is not ("pretend" or "off")) return false;
        Interlocked.Exchange(ref _mode, mode);
        return true;
    }
}
#endif
