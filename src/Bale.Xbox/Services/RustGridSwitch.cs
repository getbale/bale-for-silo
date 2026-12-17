#if DEBUG_SERVER
using Windows.Storage;
#endif

namespace Bale.Xbox.Services;

/// <summary>
/// The debug switch `rust-grid` (docs/debug-tools.md): every grid page RustGridPage supports (History, Watchlist,
/// Favorites, Explore all, a Collection, a library's Collections and Browse; GridPages.For) opens as RustGridPage, drawn by
/// native/bale-ui, instead of CatalogGridPage. Kept in local settings across starts. On by default.
/// </summary>
internal static class RustGridSwitch
{
#if DEBUG_SERVER
    private const string Key = "debug.rustGrid";

    internal static bool Enabled
    {
        get => !ApplicationData.Current.LocalSettings.Values.TryGetValue(Key, out var value) || value is not false;
        set => ApplicationData.Current.LocalSettings.Values[Key] = value;
    }
#else
    internal static bool Enabled => true;
#endif
}
