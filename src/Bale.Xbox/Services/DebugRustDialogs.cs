#if DEBUG_SERVER
using Windows.Storage;

namespace Bale.Xbox.Services;

/// <summary>
/// The debug switch `rust-dialogs` (docs/debug-tools.md): SkylineModalDialog (Sign out, Leave Bale? and the other
/// plain confirmations) is drawn by native/bale-ui in a slot of its own, over Rust and XAML pages alike; the dialog
/// keeps what its buttons do, Back and the focus boundary. Kept in local settings across starts; off by default.
/// </summary>
internal static class DebugRustDialogs
{
    private const string Key = "debug.rustDialogs";

    internal static bool Enabled
    {
        get => ApplicationData.Current.LocalSettings.Values.TryGetValue(Key, out var value) && value is true;
        set => ApplicationData.Current.LocalSettings.Values[Key] = value;
    }
}
#endif
