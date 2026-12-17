#if DEBUG_SERVER
using Windows.Storage;
#endif

namespace Bale.Xbox.Services;

/// <summary>
/// The debug switch `rust-profiles` (docs/debug-tools.md): Who's watching (title, pictures, names, buttons) is drawn by
/// native/bale-ui; ProfilesPage keeps its logic, the PIN pad and its dialogs. Kept in local settings across starts. On by default.
/// </summary>
internal static class RustProfilesSwitch
{
#if DEBUG_SERVER
    private const string Key = "debug.rustProfiles";

    internal static bool Enabled
    {
        get => !ApplicationData.Current.LocalSettings.Values.TryGetValue(Key, out var value) || value is not false;
        set => ApplicationData.Current.LocalSettings.Values[Key] = value;
    }
#else
    internal static bool Enabled => true;
#endif
}
