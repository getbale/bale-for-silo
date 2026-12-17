#if DEBUG_SERVER
using Windows.Storage;
#endif

namespace Bale.Xbox.Services;

/// <summary>
/// The debug switch `rust-detail` (docs/debug-tools.md): a movie's Detail page opens as RustDetailPage, drawn by
/// native/bale-ui, instead of DetailPage (ShellPage.OpenDetail*). Kept in local settings across starts. On by default.
/// </summary>
internal static class RustDetailSwitch
{
#if DEBUG_SERVER
    private const string Key = "debug.rustDetail";

    internal static bool Enabled
    {
        get => !ApplicationData.Current.LocalSettings.Values.TryGetValue(Key, out var value) || value is not false;
        set => ApplicationData.Current.LocalSettings.Values[Key] = value;
    }
#else
    internal static bool Enabled => true;
#endif
}
