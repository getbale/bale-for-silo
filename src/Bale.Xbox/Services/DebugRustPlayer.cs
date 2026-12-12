#if DEBUG_SERVER
using Windows.Storage;

namespace Bale.Xbox.Services;

/// <summary>
/// The debug switch `rust-player` (docs/debug-tools.md): the player's on-screen controls (title, timeline bar, times
/// and buttons) are drawn by native/bale-ui; PlayerPage keeps the video, the pipeline, subtitles, stats and every
/// action. Kept in local settings across starts; off by default.
/// </summary>
internal static class DebugRustPlayer
{
    private const string Key = "debug.rustPlayer";

    internal static bool Enabled
    {
        get => ApplicationData.Current.LocalSettings.Values.TryGetValue(Key, out var value) && value is true;
        set => ApplicationData.Current.LocalSettings.Values[Key] = value;
    }
}
#endif
