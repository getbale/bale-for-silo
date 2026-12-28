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

    [DllImport(Library, ExactSpelling = true)] public static extern SpeedHandle bale_core_speed_create(byte quick, int targetKbps, byte hasTarget);
    [DllImport(Library, ExactSpelling = true)] public static extern void bale_core_speed_destroy(nint handle);
    [DllImport(Library, ExactSpelling = true)] public static extern void bale_core_speed_add(SpeedHandle handle, long elapsedMs, long bytes);
    [DllImport(Library, ExactSpelling = true)] public static extern long bale_core_speed_stop_at(SpeedHandle handle, long nowMs);
    [DllImport(Library, ExactSpelling = true)] public static extern byte bale_core_speed_result(SpeedHandle handle, long stopMs, long endedMs, byte hasEnded, NativeSpeedResult* output);
    [DllImport(Library, ExactSpelling = true)] public static extern void bale_core_speed_window_kbps(SpeedHandle handle, byte** output, nuint* outputLength);
}
