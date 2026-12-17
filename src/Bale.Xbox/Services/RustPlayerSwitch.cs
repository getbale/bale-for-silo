#if DEBUG_SERVER
using Windows.Storage;
#endif

namespace Bale.Xbox.Services;

/// <summary>
/// The debug switch `rust-player` (docs/debug-tools.md): the player's on-screen controls (title, timeline bar, times
/// and buttons) are drawn by native/bale-ui; PlayerPage keeps the video, the pipeline, subtitles, stats and every
/// action. Kept in local settings across starts. On by default.
/// </summary>
internal static class RustPlayerSwitch
{
#if DEBUG_SERVER
    private const string Key = "debug.rustPlayer";

    internal static bool Enabled
    {
        get => !ApplicationData.Current.LocalSettings.Values.TryGetValue(Key, out var value) || value is not false;
        set => ApplicationData.Current.LocalSettings.Values[Key] = value;
    }
#else
    internal static bool Enabled => true;
#endif
}
