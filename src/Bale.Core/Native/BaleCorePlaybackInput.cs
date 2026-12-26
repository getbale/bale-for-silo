using System.Runtime.InteropServices;

namespace Bale.Core.Native;

// Fixed-layout C ABI for playback remote/hold-key input state (native/bale-core/src/abi_playback_input.rs):
// small state machines live in blittable structs owned by the C# wrappers and passed by ref/pointer.

[StructLayout(LayoutKind.Sequential)]
internal struct NativeControlsState
{
    public long HideAfterMs;
    public long LastInput;
    public byte Visible;
    public byte Pad0;
    public byte Pad1;
    public byte Pad2;
    public byte Pad3;
    public byte Pad4;
    public byte Pad5;
    public byte Pad6;
}

[StructLayout(LayoutKind.Sequential)]
internal struct NativeScrubState
{
    public byte HasPreview;
    public byte Pad0;
    public byte Pad1;
    public byte Pad2;
    public byte Pad3;
    public byte Pad4;
    public byte Pad5;
    public byte Pad6;
    public double Preview;
}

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

[StructLayout(LayoutKind.Sequential)]
internal struct NativeTransportDedupState
{
    public long WindowMs;
    public long LastKey;
    public long LastSystem;
}

internal static unsafe class BaleCorePlaybackInput
{
    private const string Library = "bale_native";

    [DllImport(Library, ExactSpelling = true)]
    public static extern void bale_core_controls_state_init(ref NativeControlsState state, long hideAfterMs);

    [DllImport(Library, ExactSpelling = true)]
    public static extern void bale_core_controls_state_show(ref NativeControlsState state, long nowMs);

    [DllImport(Library, ExactSpelling = true)]
    public static extern void bale_core_controls_state_input(ref NativeControlsState state, long nowMs);

    [DllImport(Library, ExactSpelling = true)]
    public static extern void bale_core_controls_state_hide(ref NativeControlsState state);

    [DllImport(Library, ExactSpelling = true)]
    public static extern byte bale_core_controls_state_should_hide(in NativeControlsState state, long nowMs, byte scrubbing);

    [DllImport(Library, ExactSpelling = true)]
    public static extern void bale_core_scrub_init(ref NativeScrubState state);

    [DllImport(Library, ExactSpelling = true)]
    public static extern double bale_core_scrub_nudge(
        ref NativeScrubState state,
        double position,
        byte hasDuration,
        double duration,
        byte forward);

    [DllImport(Library, ExactSpelling = true)]
    public static extern byte bale_core_scrub_commit(ref NativeScrubState state, out double target);

    [DllImport(Library, ExactSpelling = true)]
    public static extern void bale_core_scrub_cancel(ref NativeScrubState state);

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

    [DllImport(Library, ExactSpelling = true)]
    public static extern void bale_core_transport_dedup_init(ref NativeTransportDedupState state, long windowMs);

    [DllImport(Library, ExactSpelling = true)]
    public static extern byte bale_core_transport_dedup_accept_key(ref NativeTransportDedupState state, long nowMs);

    [DllImport(Library, ExactSpelling = true)]
    public static extern byte bale_core_transport_dedup_accept_system(ref NativeTransportDedupState state, long nowMs);
}
