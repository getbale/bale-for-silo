using Bale.Core.Native;
using Bale.Core.Settings;

namespace Bale.Xbox.Services;

/// <summary>
/// The console's closed-caption settings (Settings › Accessibility › Closed captions), which Rust reads
/// (native/bale-native/src/console/captions.rs), for the player's subtitles. Null when they can't be read; never throws.
/// </summary>
internal static class SystemCaptions
{
    internal static SystemCaptionStyle? Read()
    {
        try { return ConsoleFacts.Read("caption_style", ConsoleAnswer.CaptionStyle); }
        catch (Exception ex)
        {
            Log.Info($"System captions: read FAILS ({ex.GetType().Name} 0x{unchecked((uint)ex.HResult):X8})");
            return null;
        }
    }
}
