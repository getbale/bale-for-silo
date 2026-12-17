#if DEBUG_SERVER
using Windows.Storage;
#endif

namespace Bale.Xbox.Services;

/// <summary>
/// The debug switch `rust-shell` (docs/debug-tools.md): the shell's top bar (wordmark, tabs and avatar) and its menus
/// are drawn by native/bale-ui and keyed through the shell model; the XAML bar stays, invisible, until it is deleted.
/// On by default since step 4a; off brings the XAML bar back (an escape hatch for one round). Kept in local settings
/// across starts; applies when the shell next shows.
/// </summary>
internal static class RustShellSwitch
{
#if DEBUG_SERVER
    private const string Key = "debug.rustShell";

    internal static bool Enabled
    {
        get => !ApplicationData.Current.LocalSettings.Values.TryGetValue(Key, out var value) || value is not false;
        set => ApplicationData.Current.LocalSettings.Values[Key] = value;
    }
#else
    internal static bool Enabled => true;
#endif
}
