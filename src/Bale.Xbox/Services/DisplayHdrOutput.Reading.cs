using Bale.Core.Native;
using Bale.Core.Playback;

namespace Bale.Xbox.Services;

/// <summary>What the display is now, which Rust reads (native/bale-native/src/console/display.rs). UI thread.</summary>
internal sealed partial class DisplayHdrOutput
{
    /// <summary>What the connected display shows of HDR, and how sure that is.</summary>
    internal static DisplayHdr CurrentHdrClaims() => ConsoleFacts.Read("display_hdr", ConsoleAnswer.DisplayHdr)!;

    /// <summary>The current HDMI mode's raw pixel size (UI thread), or null if it cannot be read.</summary>
    internal static (int Width, int Height)? CurrentRawSize() =>
        ConsoleFacts.Read("display_size", ConsoleAnswer.DisplaySize) is { } size ? (size.Width, size.Height) : null;

    /// <summary>
    /// The current display mode's raw size (0 = unknown) and whether it is SDR, as a playback's route sees them (UI
    /// thread); null if they cannot be read.
    /// </summary>
    internal static (int Width, int Height, bool SdrDisplay)? CurrentFacts()
    {
        try
        {
            var size = CurrentRawSize() ?? (0, 0);
            return (size.Width, size.Height, !ConsoleToneMapPolicy.HasHdrOutput(CurrentHdrClaims().Hdr));
        }
        catch (Exception ex)
        {
            Log.Info($"player: display facts unavailable ({ex.GetType().Name})");
            return null;
        }
    }

    /// <summary>The current HDMI mode's bits per pixel (UI thread), or null if it cannot be read.</summary>
    internal static int? CurrentBitsPerPixel() => ConsoleFacts.Read("display_bits_per_pixel", ConsoleAnswer.Number);

    /// <summary>The current mode and range for the stats (UI thread), or "unavailable".</summary>
    internal static string CurrentModeText() => ConsoleFacts.Read("display_mode_text", ConsoleAnswer.Text)!;
}
