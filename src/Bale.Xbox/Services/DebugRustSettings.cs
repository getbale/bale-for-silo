#if DEBUG_SERVER
using Windows.Storage;

namespace Bale.Xbox.Services;

/// <summary>
/// The debug switch `rust-settings` (docs/debug-tools.md): SettingsPage's frame (title, categories, rows) is drawn by
/// native/bale-ui; the page keeps every setting and its panels. Kept in local settings across starts; off by default.
/// </summary>
internal static class DebugRustSettings
{
    private const string Key = "debug.rustSettings";

    internal static bool Enabled
    {
        get => ApplicationData.Current.LocalSettings.Values.TryGetValue(Key, out var value) && value is true;
        set => ApplicationData.Current.LocalSettings.Values[Key] = value;
    }
}
#endif
