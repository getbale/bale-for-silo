#if DEBUG_SERVER
using Windows.Storage;

namespace Bale.Xbox.Services;

/// <summary>
/// The debug switch `rust-grid` (docs/debug-tools.md): Watch History opens RustGridPage, drawn by native/bale-ui, instead
/// of CatalogGridPage. Kept in local settings across starts; off by default.
/// </summary>
internal static class DebugRustGrid
{
    private const string Key = "debug.rustGrid";

    internal static bool Enabled
    {
        get => ApplicationData.Current.LocalSettings.Values.TryGetValue(Key, out var value) && value is true;
        set => ApplicationData.Current.LocalSettings.Values[Key] = value;
    }
}
#endif
