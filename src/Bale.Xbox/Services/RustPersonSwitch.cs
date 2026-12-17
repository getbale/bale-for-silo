#if DEBUG_SERVER
using Windows.Storage;
#endif

namespace Bale.Xbox.Services;

/// <summary>
/// The debug switch `rust-person` (docs/debug-tools.md): a person's page opened from the Rust Detail page's Cast &amp;
/// Crew opens as RustPersonPage, drawn by native/bale-ui, instead of PersonPage. Kept in local settings across starts;
/// on by default.
/// </summary>
internal static class RustPersonSwitch
{
#if DEBUG_SERVER
    private const string Key = "debug.rustPerson";

    internal static bool Enabled
    {
        get => !ApplicationData.Current.LocalSettings.Values.TryGetValue(Key, out var value) || value is not false;
        set => ApplicationData.Current.LocalSettings.Values[Key] = value;
    }
#else
    internal static bool Enabled => true;
#endif
}
