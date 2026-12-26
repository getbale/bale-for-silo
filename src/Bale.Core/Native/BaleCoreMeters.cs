using System.Runtime.InteropServices;
using System.Text;
using Microsoft.Win32.SafeHandles;

namespace Bale.Core.Native;

// The handle ABI (native/bale-core/src/abi_meters.rs): per-frame and per-read state that lives in
// Rust between calls (frame imports are in BaleCoreMeters.Debug.cs). Plain structs and numbers, no JSON.
// Layouts must match the #[repr(C)] structs.

[StructLayout(LayoutKind.Sequential)]
internal struct NativeSpeedResult
{
    public int Kbps;
    public int DurationMs;
    public long Bytes;
    public byte LowerBound;
}

[StructLayout(LayoutKind.Sequential)]
internal struct NativePlaybackStall
{
    public double StartSeconds;
    public double EndSeconds;
    public byte Network;
    private byte _pad0;
    private byte _pad1;
    private byte _pad2;
    private byte _pad3;
    private byte _pad4;
    private byte _pad5;
    private byte _pad6;

    public readonly Playback.PlaybackStall ToManaged() => new(StartSeconds, EndSeconds, Network != 0);
}

[StructLayout(LayoutKind.Sequential)]
internal struct NativeSmoothnessSnapshot
{
    public ulong DroppedFrames;
    public double MissedFrames;
    public double MissedPercent;
    public long Stalls;
    public double StalledSeconds;
    public double LongestStallSeconds;
    public long RecentStalls;
    public double RecentStalledSeconds;
    public long NetworkStalls;
    public double NetworkStalledSeconds;
    public double WallSeconds;
    public double MediaSeconds;
    public double ActiveSeconds;
    public byte HasMissedFrames;
    public byte HasMissedPercent;
    private byte _pad0;
    private byte _pad1;
    private byte _pad2;
    private byte _pad3;
    private byte _pad4;
    private byte _pad5;

    public readonly Playback.PlaybackSmoothnessSnapshot ToManaged() => new(
        DroppedFrames,
        HasMissedFrames != 0 ? MissedFrames : null,
        HasMissedPercent != 0 ? MissedPercent : null,
        Stalls,
        StalledSeconds,
        LongestStallSeconds,
        RecentStalls,
        RecentStalledSeconds,
        NetworkStalls,
        NetworkStalledSeconds,
        WallSeconds,
        MediaSeconds,
        ActiveSeconds);
}

internal sealed class SmoothnessHandle() : SafeHandleZeroOrMinusOneIsInvalid(true)
{
    protected override bool ReleaseHandle() { BaleCoreMeters.bale_core_smoothness_destroy(handle); return true; }
}

internal sealed class ThroughputHandle() : SafeHandleZeroOrMinusOneIsInvalid(true)
{
    protected override bool ReleaseHandle() { BaleCoreMeters.bale_core_throughput_destroy(handle); return true; }
}

internal sealed class SpeedHandle() : SafeHandleZeroOrMinusOneIsInvalid(true)
{
    protected override bool ReleaseHandle() { BaleCoreMeters.bale_core_speed_destroy(handle); return true; }
}

internal static unsafe partial class BaleCoreMeters
{
    private const string Library = "bale_native";
    /// <summary>"None" for an i64 result.</summary>
    public const long None = long.MinValue;

    /// <summary>Checks the library's ABI version once, like every JSON call does.</summary>
    public static void EnsureLoaded() => BaleCoreNative.EnsureLoaded();

    /// <summary>Reads and releases a text buffer the library handed out.</summary>
    public static string TakeText(byte* buffer, nuint length)
    {
        try { return buffer is null ? string.Empty : Encoding.UTF8.GetString(buffer, checked((int)length)); }
        finally { BaleCoreNative.Free(buffer, length); }
    }

    [DllImport(Library, ExactSpelling = true)] public static extern ThroughputHandle bale_core_throughput_create();
    [DllImport(Library, ExactSpelling = true)] public static extern void bale_core_throughput_destroy(nint handle);
    [DllImport(Library, ExactSpelling = true)] public static extern long bale_core_throughput_sample(ThroughputHandle handle, long bytes, long ticks);

    [DllImport(Library, ExactSpelling = true)] public static extern SpeedHandle bale_core_speed_create(byte quick, int targetKbps, byte hasTarget);
    [DllImport(Library, ExactSpelling = true)] public static extern void bale_core_speed_destroy(nint handle);
    [DllImport(Library, ExactSpelling = true)] public static extern void bale_core_speed_add(SpeedHandle handle, long elapsedMs, long bytes);
    [DllImport(Library, ExactSpelling = true)] public static extern long bale_core_speed_stop_at(SpeedHandle handle, long nowMs);
    [DllImport(Library, ExactSpelling = true)] public static extern byte bale_core_speed_result(SpeedHandle handle, long stopMs, long endedMs, byte hasEnded, NativeSpeedResult* output);
    [DllImport(Library, ExactSpelling = true)] public static extern void bale_core_speed_window_kbps(SpeedHandle handle, byte** output, nuint* outputLength);

    [DllImport(Library, ExactSpelling = true)] public static extern SmoothnessHandle bale_core_smoothness_create();
    [DllImport(Library, ExactSpelling = true)] public static extern void bale_core_smoothness_destroy(nint handle);
    [DllImport(Library, ExactSpelling = true)] public static extern byte bale_core_smoothness_begin_mount(SmoothnessHandle handle, double seconds, NativePlaybackStall* outStall);
    [DllImport(Library, ExactSpelling = true)] public static extern byte bale_core_smoothness_observe(SmoothnessHandle handle, int kind, double seconds, byte network, NativePlaybackStall* outStall);
    [DllImport(Library, ExactSpelling = true)] public static extern void bale_core_smoothness_observe_dropped(SmoothnessHandle handle, ulong dropped);
    [DllImport(Library, ExactSpelling = true)] public static extern void bale_core_smoothness_observe_position(SmoothnessHandle handle, double position);
    [DllImport(Library, ExactSpelling = true)] public static extern void bale_core_smoothness_note_network_wait(SmoothnessHandle handle, byte network);
    [DllImport(Library, ExactSpelling = true)] public static extern byte bale_core_smoothness_read(SmoothnessHandle handle, double seconds, double framesPerSecond, byte hasFps, NativeSmoothnessSnapshot* output);
}
