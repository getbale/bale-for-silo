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
    public static Playback.PlaybackFrameDeliverySnapshot FromNative(in NativeDeliverySnapshot native) => new(
        native.LateFrames, native.RecentLateFrames, (native.Flags & 1) != 0 ? native.DeliveredAheadSeconds : null,
        native.TotalFramesDelivered, (native.Flags & 2) != 0 ? native.MinDeliveredAheadSeconds : null,
        (native.Flags & 2) != 0 ? native.MedianDeliveredAheadSeconds : null);

    [DllImport(Library, ExactSpelling = true)] public static extern FramesHandle bale_core_frames_create(byte collectAhead);
    [DllImport(Library, ExactSpelling = true)] public static extern void bale_core_frames_destroy(nint handle);
    [DllImport(Library, ExactSpelling = true)] public static extern void bale_core_frames_process(FramesHandle handle, NativeFrameRecord* records, nuint count);
    [DllImport(Library, ExactSpelling = true)] public static extern byte bale_core_frames_read(FramesHandle handle, long position, long nowMs, NativeDeliverySnapshot* output);
}
#endif
