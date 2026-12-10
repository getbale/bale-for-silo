#if DEBUG_SERVER
namespace Bale.Xbox.Services;

/// <summary>
/// Memory-only engine notify log switch (bale-debug.sh engine-events), off after restart. On, bale_gpu keeps every
/// IMFMediaEngine event except timeupdate/progress of the open session and every later one, and EngineBackend's poll
/// writes them as <c>engine: notify</c> / <c>engine: error</c> lines.
/// </summary>
internal static class DebugEngineEventsSwitch
{
    private static int _on;

    internal static bool Enabled => Volatile.Read(ref _on) != 0;

    /// <summary>Sets the switch here and in bale_gpu; the native HRESULT (negative when bale_gpu refused it).</summary>
    internal static int Set(bool on)
    {
        var hr = EngineBackend.SetNotifyLog(on);
        if (hr >= 0) Volatile.Write(ref _on, on ? 1 : 0);
        return hr;
    }
}
#endif
