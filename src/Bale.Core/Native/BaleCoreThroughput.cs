using System.Runtime.InteropServices;

namespace Bale.Core.Native;

// Allocation-free C ABI for throughput evidence (native/bale-core/src/abi_throughput.rs).

[StructLayout(LayoutKind.Sequential)]
internal struct NativePlanThroughputState
{
    public long LastBytes;
    public long WindowStartMs;
    public long WindowBytes;
    public long Bytes;
    public long Ms;
    public byte WindowOpen;
    private byte _pad0;
    private byte _pad1;
    private byte _pad2;
    private byte _pad3;
    private byte _pad4;
    private byte _pad5;
    private byte _pad6;
}

[StructLayout(LayoutKind.Sequential)]
internal struct NativeSegmentThroughputState
{
    public long LastBytes;
    public long LastUs;
    public long Bytes;
    public long Us;
}

[StructLayout(LayoutKind.Sequential)]
internal readonly struct NativeThroughputKbpsResult
{
    public readonly int Kbps;
    public readonly byte HasValue;
    private readonly byte _pad0;
    private readonly byte _pad1;
    private readonly byte _pad2;
}

internal static unsafe class BaleCoreThroughput
{
    private const string Library = "bale_native";
    private const uint AbiVersion = 1;

    static BaleCoreThroughput()
    {
        if (bale_core_throughput_abi_version() != AbiVersion)
            throw new InvalidOperationException("bale_core throughput ABI does not match Bale.Core.");
    }

    internal static void ResetPlan(ref NativePlanThroughputState state)
    {
        fixed (NativePlanThroughputState* ptr = &state)
            bale_core_plan_throughput_reset(ptr);
    }

    internal static void ObservePlan(ref NativePlanThroughputState state, bool sameSource, long downloadedBytes, long nowMs)
    {
        fixed (NativePlanThroughputState* ptr = &state)
            bale_core_plan_throughput_observe(ptr, Convert.ToByte(sameSource), downloadedBytes, nowMs);
    }

    internal static int? PlanKbps(in NativePlanThroughputState state)
    {
        fixed (NativePlanThroughputState* ptr = &state)
        {
            var result = bale_core_plan_throughput_kbps(ptr);
            return result.HasValue != 0 ? result.Kbps : null;
        }
    }

    internal static void ResetSegment(ref NativeSegmentThroughputState state)
    {
        fixed (NativeSegmentThroughputState* ptr = &state)
            bale_core_segment_throughput_reset(ptr);
    }

    internal static void ObserveSegment(ref NativeSegmentThroughputState state, bool sameSource, long transferBytes, long transferTimeTicks)
    {
        fixed (NativeSegmentThroughputState* ptr = &state)
            bale_core_segment_throughput_observe(ptr, Convert.ToByte(sameSource), transferBytes, transferTimeTicks);
    }

    internal static int? SegmentKbps(in NativeSegmentThroughputState state)
    {
        fixed (NativeSegmentThroughputState* ptr = &state)
        {
            var result = bale_core_segment_throughput_kbps(ptr);
            return result.HasValue != 0 ? result.Kbps : null;
        }
    }

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern uint bale_core_throughput_abi_version();

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern void bale_core_plan_throughput_reset(NativePlanThroughputState* state);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern void bale_core_plan_throughput_observe(
        NativePlanThroughputState* state, byte sameSource, long downloadedBytes, long nowMs);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern NativeThroughputKbpsResult bale_core_plan_throughput_kbps(NativePlanThroughputState* state);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern void bale_core_segment_throughput_reset(NativeSegmentThroughputState* state);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern void bale_core_segment_throughput_observe(
        NativeSegmentThroughputState* state, byte sameSource, long transferBytes, long transferTimeTicks);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern NativeThroughputKbpsResult bale_core_segment_throughput_kbps(NativeSegmentThroughputState* state);
}
