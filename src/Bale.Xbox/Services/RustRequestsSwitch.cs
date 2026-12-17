#if DEBUG_SERVER
using Windows.Storage;
#endif

namespace Bale.Xbox.Services;

/// <summary>
/// The debug switch `rust-requests` (docs/debug-tools.md): the Requests page's marquee, rows of request posters and
/// its loading, empty and error states are drawn by native/bale-ui; RequestsPage keeps the art and tint behind them,
/// the data, the toast, the action dialog and every action. Kept in local settings across starts. On by default.
/// </summary>
internal static class RustRequestsSwitch
{
#if DEBUG_SERVER
    private const string Key = "debug.rustRequests";

    internal static bool Enabled
    {
        get => !ApplicationData.Current.LocalSettings.Values.TryGetValue(Key, out var value) || value is not false;
        set => ApplicationData.Current.LocalSettings.Values[Key] = value;
    }
#else
    internal static bool Enabled => true;
#endif
}
