#if DEBUG_SERVER
using System.Runtime.InteropServices;

namespace Bale.Xbox.Services;

/// <summary>
/// Memory-only engine notify log switch (bale-debug.sh engine-events), off after restart. On, bale_gpu keeps every
/// IMFMediaEngine event except timeupdate/progress of the open session and every later one, and the film's worker
/// (native/bale-native/src/film/probes.rs) writes them as <c>engine: notify</c> / <c>engine: error</c> lines.
/// </summary>
internal static class DebugEngineEventsSwitch
{
    private static int _on;

    internal static bool Enabled => Volatile.Read(ref _on) != 0;

    /// <summary>Sets the switch here and in bale_gpu; the native HRESULT (negative when bale_gpu refused it).</summary>
    internal static int Set(bool on)
    {
        int hr;
        try { hr = bale_gpu_engine_notify_log(on ? 1u : 0u); }
        catch (Exception ex) { return ex.HResult; }
        if (hr >= 0) Volatile.Write(ref _on, on ? 1 : 0);
        return hr;
    }

    [DllImport("bale_gpu.dll", ExactSpelling = true)] private static extern int bale_gpu_engine_notify_log(uint on);
}
#endif
