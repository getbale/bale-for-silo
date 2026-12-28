using Bale.Core.Native;
using Bale.Core.Playback;

namespace Bale.Xbox.Services;

/// <summary>What the display is now, which Rust reads (native/bale-native/src/console/display.rs). UI thread.</summary>
internal sealed partial class DisplayHdrOutput
{
    /// <summary>What the connected display shows of HDR, and how sure that is.</summary>
    internal static DisplayHdr CurrentHdrClaims() => ConsoleFacts.Read("display_hdr", ConsoleAnswer.DisplayHdr)!;

    /// <summary>The current mode and range for the stats (UI thread), or "unavailable".</summary>
    internal static string CurrentModeText() => ConsoleFacts.Read("display_mode_text", ConsoleAnswer.Text)!;
}
