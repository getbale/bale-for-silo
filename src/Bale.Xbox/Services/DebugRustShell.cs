#if DEBUG_SERVER
using Windows.Storage;

namespace Bale.Xbox.Services;

/// <summary>
/// The debug switch `rust-shell` (docs/debug-tools.md): the shell's top bar (wordmark and tabs) is drawn by
/// native/bale-ui in a slot of its own; the XAML tab buttons stay, invisible, with focus, keys, routes and the menus.
/// The avatar stays XAML. Kept in local settings across starts; off by default; applies when the shell next shows.
/// </summary>
internal static class DebugRustShell
{
    private const string Key = "debug.rustShell";

    internal static bool Enabled
    {
        get => ApplicationData.Current.LocalSettings.Values.TryGetValue(Key, out var value) && value is true;
        set => ApplicationData.Current.LocalSettings.Values[Key] = value;
    }
}
#endif
