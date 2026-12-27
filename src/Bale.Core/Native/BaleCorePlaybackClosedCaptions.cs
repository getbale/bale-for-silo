using System.Runtime.InteropServices;

namespace Bale.Core.Native;

// The rows of the closed captions in the player's menus (native/bale-core/src/abi_playback_closed_captions.rs).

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

internal static class BaleCorePlaybackClosedCaptions
{
    private const string Library = "bale_native";

    [DllImport(Library, ExactSpelling = true)]
    public static extern byte bale_core_cc_track_index_of(uint channel, out int index);

    [DllImport(Library, ExactSpelling = true)]
    public static extern byte bale_core_cc_channel_of(int trackIndex, out uint channel);

    [DllImport(Library, ExactSpelling = true)]
    public static extern uint bale_core_cc_state_listed(in NativeClosedCaptionsState state);

    [DllImport(Library, ExactSpelling = true)]
    public static extern byte bale_core_cc_state_uses_short_title(in NativeClosedCaptionsState state, uint channel);
}
