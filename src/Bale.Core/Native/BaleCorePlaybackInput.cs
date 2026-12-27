using System.Runtime.InteropServices;

namespace Bale.Core.Native;

// Fixed-layout C ABI for the player's keys (native/bale-core/src/abi_playback_input.rs): what a key does, the chapter that a
// bumper goes to, and a held trigger's scan, which lives in a blittable struct that PlaybackHoldScan owns.

[StructLayout(LayoutKind.Sequential)]
internal struct NativeHoldScanState
{
    public long DelayMs;
    public double Rate;
    public long PressedAt;
    public long LastTick;
    public double Target;
    public int Direction;
    public byte HasTarget;
    public byte Pad0;
    public byte Pad1;
    public byte Pad2;
}

internal static unsafe class BaleCorePlaybackInput
{
    private const string Library = "bale_native";

    [DllImport(Library, ExactSpelling = true)]
    public static extern void bale_core_hold_scan_init(ref NativeHoldScanState state, long delayMs, double rate);

    [DllImport(Library, ExactSpelling = true)]
    public static extern void bale_core_hold_scan_press(ref NativeHoldScanState state, byte forward, long nowMs);

    [DllImport(Library, ExactSpelling = true)]
    public static extern byte bale_core_hold_scan_tick(
        ref NativeHoldScanState state,
        long nowMs,
        double origin,
        byte hasDuration,
        double duration,
        out double target);

    [DllImport(Library, ExactSpelling = true)]
    public static extern byte bale_core_hold_scan_release(ref NativeHoldScanState state, out double target);

    [DllImport(Library, ExactSpelling = true)]
    public static extern int bale_core_remote_key_action(
        int key,
        byte keyDown,
        byte firstDown,
        byte cleanPlayback,
        byte modifier);

    [DllImport(Library, ExactSpelling = true)]
    public static extern byte bale_core_chapters_target(
        double* starts,
        nuint startsLen,
        double position,
        byte forward,
        out double target);
}
