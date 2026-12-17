#if DEBUG_SERVER
using Windows.Storage;
#endif

namespace Bale.Xbox.Services;

/// <summary>
/// The debug switch `rust-search` (docs/debug-tools.md): the top bar's Search opens RustSearchPage, drawn by
/// native/bale-ui around a XAML text field, instead of SearchPage. Kept in local settings across starts. On by default.
/// </summary>
internal static class RustSearchSwitch
{
#if DEBUG_SERVER
    private const string Key = "debug.rustSearch";

    internal static bool Enabled
    {
        get => !ApplicationData.Current.LocalSettings.Values.TryGetValue(Key, out var value) || value is not false;
        set => ApplicationData.Current.LocalSettings.Values[Key] = value;
    }
#else
    internal static bool Enabled => true;
#endif
}
