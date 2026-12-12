#if DEBUG_SERVER
using Windows.Storage;

namespace Bale.Xbox.Services;

/// <summary>
/// The debug switch `rust-detail` (docs/debug-tools.md): a movie's Detail page opens as RustDetailPage, drawn by
/// native/bale-ui, instead of DetailPage (ShellPage.OpenDetail*). Kept in local settings across starts; off by default.
/// </summary>
internal static class DebugRustDetail
{
    private const string Key = "debug.rustDetail";

    internal static bool Enabled
    {
        get => ApplicationData.Current.LocalSettings.Values.TryGetValue(Key, out var value) && value is true;
        set => ApplicationData.Current.LocalSettings.Values[Key] = value;
    }
}
#endif
