#if DEBUG_SERVER
namespace Bale.Xbox.Services;

/// <summary>Memory-only HLS/progressive reproduction switch; captured once per attempt, absent in production.</summary>
internal static class DebugPlaybackDelivery
{
    private static string _mode = "auto";

    internal static string Mode => Volatile.Read(ref _mode);

    internal static bool TrySet(string? mode)
    {
        if (mode is not ("auto" or "hls" or "hls-h264" or "progressive")) return false;
        Interlocked.Exchange(ref _mode, mode);
        return true;
    }
}
#endif
