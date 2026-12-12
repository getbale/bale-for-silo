#if DEBUG_SERVER
using Windows.Storage;

namespace Bale.Xbox.Services;

/// <summary>
/// The debug switch `rust-profiles` (docs/debug-tools.md): Who's watching (title, pictures, names, buttons) is drawn by
/// native/bale-ui; ProfilesPage keeps its logic, the PIN pad and its dialogs. Kept in local settings across starts; off by default.
/// </summary>
internal static class DebugRustProfiles
{
    private const string Key = "debug.rustProfiles";

    internal static bool Enabled
    {
        get => ApplicationData.Current.LocalSettings.Values.TryGetValue(Key, out var value) && value is true;
        set => ApplicationData.Current.LocalSettings.Values[Key] = value;
    }
}
#endif
