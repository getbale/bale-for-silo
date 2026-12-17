#if DEBUG_SERVER
using Windows.Storage;
#endif

namespace Bale.Xbox.Services;

/// <summary>
/// The debug switch `rust-signin` (docs/debug-tools.md): the sign-in server page (column and phone card) is drawn by
/// native/bale-ui; MainPage keeps its logic and the text boxes. Kept in local settings across starts. On by default.
/// </summary>
internal static class RustSignInSwitch
{
#if DEBUG_SERVER
    private const string Key = "debug.rustSignIn";

    internal static bool Enabled
    {
        get => !ApplicationData.Current.LocalSettings.Values.TryGetValue(Key, out var value) || value is not false;
        set => ApplicationData.Current.LocalSettings.Values[Key] = value;
    }
#else
    internal static bool Enabled => true;
#endif
}
