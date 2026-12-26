using System.Runtime.InteropServices;
using Bale.Core.Playback;

namespace Bale.Core.Native;

// Allocation-free C ABI for PGS subtitle window range and refresh scheduling
// (native/bale-core/src/abi_pgs_schedule.rs).

[StructLayout(LayoutKind.Sequential)]
internal readonly struct NativePgsRange
{
    public readonly double Start;
    public readonly double End;
}

[StructLayout(LayoutKind.Sequential)]
internal readonly struct NativePgsOptionalRange(PgsSubtitleRange? value)
{
    public readonly double Start = value?.Start ?? 0;
    public readonly double End = value?.End ?? 0;
    public readonly byte HasValue = Convert.ToByte(value is not null);
    private readonly byte _pad0 = 0;
    private readonly byte _pad1 = 0;
    private readonly byte _pad2 = 0;
    private readonly byte _pad3 = 0;
    private readonly byte _pad4 = 0;
    private readonly byte _pad5 = 0;
    private readonly byte _pad6 = 0;
}

[StructLayout(LayoutKind.Sequential)]
internal readonly struct NativePgsRefreshPlanResult
{
    public readonly double FetchStart;
    public readonly double FetchEnd;
    public readonly byte CancelLoading;
    public readonly byte ClearLoaded;
    public readonly byte StartFetch;
    private readonly byte _pad0;
    private readonly byte _pad1;
    private readonly byte _pad2;
    private readonly byte _pad3;
    private readonly byte _pad4;
}

internal static class BaleCorePgsSchedule
{
    private const string Library = "bale_native";
    private const uint AbiVersion = 1;

    static BaleCorePgsSchedule()
    {
        if (bale_core_pgs_abi_version() != AbiVersion)
            throw new InvalidOperationException("bale_core PGS ABI does not match Bale.Core.");
    }

    internal static PgsSubtitleRange RangeAt(double sourceSeconds)
    {
        var range = bale_core_pgs_range_at(sourceSeconds);
        return new(range.Start, range.End);
    }

    internal static bool RangeContains(double start, double end, double sourceSeconds) =>
        bale_core_pgs_range_contains(start, end, sourceSeconds) != 0;

    internal static bool RangeNeedsRefresh(double start, double end, double sourceSeconds, double? duration) =>
        bale_core_pgs_range_needs_refresh(
            start, end, sourceSeconds, duration.GetValueOrDefault(), Convert.ToByte(duration.HasValue)) != 0;

    internal static PgsSubtitleRefreshPlan PlanRefresh(
        double sourceSeconds,
        double? durationSeconds,
        PgsSubtitleRange? loaded,
        PgsSubtitleRange? loading,
        long nowMs,
        long retryAfterMs)
    {
        var result = bale_core_pgs_plan_refresh(
            sourceSeconds,
            durationSeconds.GetValueOrDefault(),
            Convert.ToByte(durationSeconds.HasValue),
            new(loaded),
            new(loading),
            nowMs,
            retryAfterMs);
        var fetchRange = result.StartFetch != 0 ? new PgsSubtitleRange(result.FetchStart, result.FetchEnd) : null;
        return new(result.CancelLoading != 0, result.ClearLoaded != 0, result.StartFetch != 0, fetchRange);
    }

    internal static uint VideoDimension(long? size) =>
        bale_core_pgs_video_dimension(size.GetValueOrDefault(), Convert.ToByte(size.HasValue));

    internal static long RetryAfterMs(long nowMs) =>
        bale_core_pgs_retry_after_ms(nowMs);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern uint bale_core_pgs_abi_version();

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern NativePgsRange bale_core_pgs_range_at(double sourceSeconds);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern byte bale_core_pgs_range_contains(double start, double end, double sourceSeconds);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern byte bale_core_pgs_range_needs_refresh(
        double start, double end, double sourceSeconds, double duration, byte hasDuration);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern NativePgsRefreshPlanResult bale_core_pgs_plan_refresh(
        double sourceSeconds,
        double duration,
        byte hasDuration,
        NativePgsOptionalRange loaded,
        NativePgsOptionalRange loading,
        long nowMs,
        long retryAfterMs);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern uint bale_core_pgs_video_dimension(long size, byte hasSize);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern long bale_core_pgs_retry_after_ms(long nowMs);
}
