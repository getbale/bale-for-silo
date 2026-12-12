#if DEBUG_SERVER
using Windows.Storage;

namespace Bale.Xbox.Services;

/// <summary>
/// The debug switch `rust-person` (docs/debug-tools.md): a person's page opened from the Rust Detail page's Cast &amp;
/// Crew opens as RustPersonPage, drawn by native/bale-ui, instead of PersonPage. Kept in local settings across starts;
/// off by default.
/// </summary>
internal static class DebugRustPerson
{
    private const string Key = "debug.rustPerson";

    internal static bool Enabled
    {
        get => ApplicationData.Current.LocalSettings.Values.TryGetValue(Key, out var value) && value is true;
        set => ApplicationData.Current.LocalSettings.Values[Key] = value;
    }
}
#endif
