#if DEBUG_SERVER
using Windows.Storage;

namespace Bale.Xbox.Services;

/// <summary>
/// The debug switch `rust-requests` (docs/debug-tools.md): the Requests page's marquee, rows of request posters and
/// its loading, empty and error states are drawn by native/bale-ui; RequestsPage keeps the art and tint behind them,
/// the data, the toast, the action dialog and every action. Kept in local settings across starts; off by default.
/// </summary>
internal static class DebugRustRequests
{
    private const string Key = "debug.rustRequests";

    internal static bool Enabled
    {
        get => ApplicationData.Current.LocalSettings.Values.TryGetValue(Key, out var value) && value is true;
        set => ApplicationData.Current.LocalSettings.Values[Key] = value;
    }
}
#endif
