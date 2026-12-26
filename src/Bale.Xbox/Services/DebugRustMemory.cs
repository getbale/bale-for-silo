#if DEBUG_SERVER
using System.Globalization;
using System.Runtime.InteropServices;

namespace Bale.Xbox.Services;

/// <summary>Live requested Rust heap bytes, not CRT committed pages or GPU resources. Older DLLs report n/a.</summary>
internal static class DebugRustMemory
{
    internal static ulong? CoreBytes() => Read(bale_core_debug_heap_bytes);
    internal static ulong? GpuBytes() => Read(bale_gpu_debug_heap_bytes);
    /// <summary>Bytes FFmpeg's av_malloc family holds now (native patch set p2, avutil-61.dll); n/a on older builds.</summary>
    internal static ulong? FfmpegBytes() => Read(av_bale_heap_bytes);

    internal static string Describe(ulong? core, ulong? gpu, ulong? rav1g)
    {
        static string Bytes(ulong? bytes) => bytes?.ToString(CultureInfo.InvariantCulture) ?? "n/a";
        return $"Rust heap requested bytes: core {Bytes(core)}, gpu {Bytes(gpu)}, rav1g {Bytes(rav1g)}"
            + " (live Rust allocations; COM/D3D/MF and allocator overhead excluded)";
    }

    internal static ulong? Read(Func<ulong> read)
    {
        try { return read(); }
        catch (DllNotFoundException) { return null; }
        catch (EntryPointNotFoundException) { return null; }
        catch (BadImageFormatException) { return null; }
    }

    [DllImport("bale_native", ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    private static extern ulong bale_core_debug_heap_bytes();
    [DllImport("bale_gpu.dll", ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    private static extern ulong bale_gpu_debug_heap_bytes();
    [DllImport("avutil-61.dll", ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    private static extern ulong av_bale_heap_bytes();
}
#endif
