using System.Runtime.InteropServices;

namespace Bale.Core.Native;

// The closed captions' tracks (native/bale-core/src/abi_playback_closed_captions.rs).
internal static class BaleCorePlaybackClosedCaptions
{
    private const string Library = "bale_native";

    [DllImport(Library, ExactSpelling = true)]
    public static extern byte bale_core_cc_track_index_of(uint channel, out int index);
}
