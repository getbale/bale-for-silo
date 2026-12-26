using System.Runtime.InteropServices;

namespace Bale.Xbox.Services;

internal static class FfmpegVideoOutputGuardNative
{
    [Flags]
    internal enum Flags : uint
    {
        ToneMap = 1,
        AllowNv12 = 2,
        Nv12Requested = 4,
        SoftwareStage = 8,
        BaseLayer = 16,
        Rav1g = 32,
        SdrDisplay = 64,
    }

    [StructLayout(LayoutKind.Sequential)]
    internal struct Options
    {
        internal Flags Flags;
        internal int BaseLayer;
        internal long BitDepth;
        internal long Primaries;
        internal long Transfer;
        internal long Matrix;
    }

    [StructLayout(LayoutKind.Sequential)]
    internal struct Stats
    {
        internal int Verdict;
        internal int GpuEngine;
    }

    [DllImport("bale_native", ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    internal static extern unsafe int bale_video_output_guard_create(nint ffmpeg, nint source, Options* options, long id,
        delegate* unmanaged[Cdecl]<long, void> failed, nint* handle);

    [DllImport("bale_native", ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    internal static extern void bale_video_output_guard_destroy(nint handle);

    [DllImport("bale_native", ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    internal static extern Stats bale_video_output_guard_stats(nint handle);

    [DllImport("bale_native", ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    internal static extern unsafe nuint bale_video_output_guard_log(nint handle, byte* output, nuint capacity);
}
