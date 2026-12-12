#if DEBUG_SERVER
using Windows.Storage;

namespace Bale.Xbox.Services;

/// <summary>
/// The debug switch `rust-profile-editor` (docs/debug-tools.md): New profile / Edit profile and Choose a picture are drawn by native/bale-ui;
/// ProfileEditorPage keeps its logic, the name box, the picture, the panels and dialogs. Kept in local settings across starts; off by default.
/// </summary>
internal static class DebugRustProfileEditor
{
    private const string Key = "debug.rustProfileEditor";

    internal static bool Enabled
    {
        get => ApplicationData.Current.LocalSettings.Values.TryGetValue(Key, out var value) && value is true;
        set => ApplicationData.Current.LocalSettings.Values[Key] = value;
    }
}
#endif
