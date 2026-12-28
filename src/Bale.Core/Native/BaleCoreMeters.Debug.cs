#if DEBUG_SERVER
using System.Runtime.InteropServices;
using Microsoft.Win32.SafeHandles;

namespace Bale.Core.Native;

// Frame delivery is a debug-server diagnostic; shipping builds have neither these imports nor their Rust exports.

[StructLayout(LayoutKind.Sequential)]
internal struct NativeDeliverySnapshot
{
    public long LateFrames;
    public long TotalFramesDelivered;
    public int RecentLateFrames;
    public uint Flags; // bit 0: DeliveredAheadSeconds set; bit 1: Min/Median set.
    public double DeliveredAheadSeconds;
    public double MinDeliveredAheadSeconds;
    public double MedianDeliveredAheadSeconds;
}

[StructLayout(LayoutKind.Sequential)]
internal struct NativeEnvironment
{
    public double NowMilliseconds;
    public long GcPauseTotalTicks;
    public long DemandWaits;
    public long DemandWaitTicks;
    public int Gen0;
    public int Gen1;
    public int Gen2;
    public uint Flags; // bit 0: DemandWaits set; bit 1: DemandWaitTicks set.
}

[StructLayout(LayoutKind.Sequential)]
internal struct NativeFrameRecord
{
    public uint Kind;
    public uint Flags;
    public double NowMilliseconds;
    public long Timestamp;
    public long Duration;
    public long Position;
}

internal sealed class FramesHandle() : SafeHandleZeroOrMinusOneIsInvalid(true)
{
    protected override bool ReleaseHandle() { BaleCoreMeters.bale_core_frames_destroy(handle); return true; }
}

internal static unsafe partial class BaleCoreMeters
{
    public static NativeEnvironment ToNative(in Playback.PlaybackFrameEnvironmentSnapshot snapshot) => new()
    {
        NowMilliseconds = snapshot.NowMilliseconds,
        GcPauseTotalTicks = snapshot.GcPauseTotal.Ticks,
        Gen0 = snapshot.Gen0,
        Gen1 = snapshot.Gen1,
        Gen2 = snapshot.Gen2,
        DemandWaits = snapshot.DemandWaits ?? 0,
        DemandWaitTicks = snapshot.DemandWaitTime?.Ticks ?? 0,
        Flags = (snapshot.DemandWaits is null ? 0u : 1u) | (snapshot.DemandWaitTime is null ? 0u : 2u),
    };

    public static Playback.PlaybackFrameEnvironmentSnapshot FromNative(in NativeEnvironment native) => new(
        native.NowMilliseconds, TimeSpan.FromTicks(native.GcPauseTotalTicks), native.Gen0, native.Gen1, native.Gen2,
        (native.Flags & 1) != 0 ? native.DemandWaits : null,
        (native.Flags & 2) != 0 ? TimeSpan.FromTicks(native.DemandWaitTicks) : null);

    public static Playback.PlaybackFrameDeliverySnapshot FromNative(in NativeDeliverySnapshot native) => new(
        native.LateFrames, native.RecentLateFrames, (native.Flags & 1) != 0 ? native.DeliveredAheadSeconds : null,
        native.TotalFramesDelivered, (native.Flags & 2) != 0 ? native.MinDeliveredAheadSeconds : null,
        (native.Flags & 2) != 0 ? native.MedianDeliveredAheadSeconds : null);

    [DllImport(Library, ExactSpelling = true)] public static extern FramesHandle bale_core_frames_create(uint capacity, byte collectAhead);
    [DllImport(Library, ExactSpelling = true)] public static extern void bale_core_frames_destroy(nint handle);
    [DllImport(Library, ExactSpelling = true)] public static extern void bale_core_frames_add_snapshot(FramesHandle handle, NativeEnvironment* snapshot);
    [DllImport(Library, ExactSpelling = true)] public static extern void bale_core_frames_snapshot_for(FramesHandle handle, double nowMs, NativeEnvironment* output);
    [DllImport(Library, ExactSpelling = true)] public static extern void bale_core_frames_process(FramesHandle handle, NativeFrameRecord* records, nuint count);
    [DllImport(Library, ExactSpelling = true)] public static extern byte bale_core_frames_read(FramesHandle handle, long position, long nowMs, NativeDeliverySnapshot* output);
    [DllImport(Library, ExactSpelling = true)] public static extern void bale_core_frames_describe(FramesHandle handle, byte** output, nuint* outputLength);
    [DllImport(Library, ExactSpelling = true)] public static extern void bale_core_frames_reset_trace(FramesHandle handle);
}
#endif
