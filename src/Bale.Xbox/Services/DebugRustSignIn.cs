#if DEBUG_SERVER
using Windows.Storage;

namespace Bale.Xbox.Services;

/// <summary>
/// The debug switch `rust-signin` (docs/debug-tools.md): the sign-in server page (column and phone card) is drawn by
/// native/bale-ui; MainPage keeps its logic and the text boxes. Kept in local settings across starts; off by default.
/// </summary>
internal static class DebugRustSignIn
{
    private const string Key = "debug.rustSignIn";

    internal static bool Enabled
    {
        get => ApplicationData.Current.LocalSettings.Values.TryGetValue(Key, out var value) && value is true;
        set => ApplicationData.Current.LocalSettings.Values[Key] = value;
    }
}
#endif
