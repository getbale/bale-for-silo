using System.Runtime.InteropServices;
using Bale.Core.Playback;

namespace Bale.Xbox.Services;

/// <summary>Idle-only production resource cleanup, after the last film has closed (PlayerPage.DisposeMount).</summary>
internal static unsafe class PlaybackResources
{
    internal static PlaybackResourceLifetime Lifetime { get; } = new();

    [DllImport("bale_gpu.dll", ExactSpelling = true)] private static extern uint bale_gpu_lifecycle_abi_version();
    [DllImport("bale_gpu.dll", ExactSpelling = true)] private static extern int bale_gpu_trim();
    [DllImport("bale_gpu.dll", ExactSpelling = true)] private static extern ulong bale_gpu_trimmed_count();
    [DllImport("bale_gpu.dll", ExactSpelling = true)] private static extern uint bale_gpu_device_count();
    [DllImport("bale_gpu.dll", ExactSpelling = true)] private static extern int bale_gpu_trim_device(nint device);

    internal static void TrimDevice(nint device)
    {
        if (device == 0) return;
        try
        {
            var hr = bale_gpu_trim_device(device);
            if (hr < 0) Log.Info($"player resources: trim device hr=0x{unchecked((uint)hr):X8}");
        }
        catch (Exception ex) { Failure("trim device", ex); }
    }

    internal static void ReleaseIdle(string reason)
    {
        Lifetime.ReleaseIfIdle(() =>
        {
            try
            {
                var hr = bale_gpu_lifecycle_abi_version() == 1
                    ? bale_gpu_trim() : unchecked((int)0x80004002);
                if (hr < 0) Log.Info($"player: idle trim hr=0x{unchecked((uint)hr):X8}");
#if DEBUG_SERVER
                Interlocked.Increment(ref _releases);
                Log.Info($"player resources: {reason} idle-release=zc,driver-caches trim_hr=0x{unchecked((uint)hr):X8} trimmed={bale_gpu_trimmed_count()} owned_d3d11={bale_gpu_device_count()}");
#endif
            }
            catch (Exception ex) { Failure("idle trim", ex); }
            // App releases UI residency BEFORE this trim. The XAML compositor is OS-owned;
            // bale_gpu_trim only touches Bale-owned idle devices, never steals its device.
        });
    }

    private static void Failure(string operation, Exception ex) =>
        Log.Info($"player resources: {operation} type={ex.GetType().Name} hr=0x{unchecked((uint)ex.HResult):X8}");

#if DEBUG_SERVER
    private static int _releases;
    internal static string Describe()
    {
        try { return $"idle releases={Volatile.Read(ref _releases)} trimmed={bale_gpu_trimmed_count()} owned D3D11={bale_gpu_device_count()}"; }
        catch { return "unavailable"; }
    }
#endif
}
