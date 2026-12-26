using System.Runtime.InteropServices;

namespace Bale.Core.Native;

// Fixed-layout C ABI for closed caption channel state (native/bale-core/src/abi_playback_closed_captions.rs).

[StructLayout(LayoutKind.Sequential)]
internal struct NativeClosedCaptionsState
{
    public uint Channel;
    public uint Found;
    public byte Selected;
    public byte Pad0;
    public byte Pad1;
    public byte Pad2;
}

internal static unsafe class BaleCorePlaybackClosedCaptions
{
    private const string Library = "bale_native";

    [DllImport(Library, ExactSpelling = true)]
    public static extern byte bale_core_cc_is_channel(uint channel);

    [DllImport(Library, ExactSpelling = true)]
    public static extern byte bale_core_cc_track_index_of(uint channel, out int index);

    [DllImport(Library, ExactSpelling = true)]
    public static extern byte bale_core_cc_channel_of(int trackIndex, out uint channel);

    [DllImport(Library, ExactSpelling = true)]
    public static extern byte bale_core_cc_taps(byte useFfmpeg, byte* videoCodec, nuint len);

    [DllImport(Library, ExactSpelling = true)]
    public static extern void bale_core_cc_state_init(ref NativeClosedCaptionsState state);

    [DllImport(Library, ExactSpelling = true)]
    public static extern uint bale_core_cc_state_listed(in NativeClosedCaptionsState state);

    [DllImport(Library, ExactSpelling = true)]
    public static extern byte bale_core_cc_state_offers(in NativeClosedCaptionsState state, uint channel);

    [DllImport(Library, ExactSpelling = true)]
    public static extern byte bale_core_cc_state_uses_short_title(in NativeClosedCaptionsState state, uint channel);

    [DllImport(Library, ExactSpelling = true)]
    public static extern uint bale_core_cc_state_observe(ref NativeClosedCaptionsState state, uint seen);

    [DllImport(Library, ExactSpelling = true)]
    public static extern byte bale_core_cc_state_pick(ref NativeClosedCaptionsState state, uint channel, byte serverSubtitleShows, out byte needsOff);

    [DllImport(Library, ExactSpelling = true)]
    public static extern byte bale_core_cc_state_pick_track(ref NativeClosedCaptionsState state, int index, out byte detach);

    [DllImport(Library, ExactSpelling = true)]
    public static extern byte bale_core_cc_state_plan_plays(ref NativeClosedCaptionsState state, byte serverSubtitleShows);
}
