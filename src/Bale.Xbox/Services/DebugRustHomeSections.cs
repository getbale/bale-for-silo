#if DEBUG_SERVER
using Windows.Storage;

namespace Bale.Xbox.Services;

/// <summary>
/// The debug switch `rust-home-sections` (docs/debug-tools.md): Customize Home's title, pills, row cards, message and
/// hint line are drawn by native/bale-ui; HomeSectionsPage keeps the editor, the row options and Add row panels, the
/// reset prompt, saving and every action. Kept in local settings across starts; off by default.
/// </summary>
internal static class DebugRustHomeSections
{
    private const string Key = "debug.rustHomeSections";

    internal static bool Enabled
    {
        get => ApplicationData.Current.LocalSettings.Values.TryGetValue(Key, out var value) && value is true;
        set => ApplicationData.Current.LocalSettings.Values[Key] = value;
    }
}
#endif
