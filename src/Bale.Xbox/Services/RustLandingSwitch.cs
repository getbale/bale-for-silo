#if DEBUG_SERVER
using Windows.Storage;
#endif

namespace Bale.Xbox.Services;

/// <summary>
/// The debug switch `rust-landing` (docs/debug-tools.md): Home, a library's Recommended and For You open as
/// RustLandingPage, drawn by native/bale-ui, instead of BrowsePage (LandingPages.Type). Kept in local settings across
/// starts. On by default.
/// </summary>
internal static class RustLandingSwitch
{
#if DEBUG_SERVER
    private const string Key = "debug.rustLanding";

    internal static bool Enabled
    {
        get => !ApplicationData.Current.LocalSettings.Values.TryGetValue(Key, out var value) || value is not false;
        set => ApplicationData.Current.LocalSettings.Values[Key] = value;
    }
#else
    internal static bool Enabled => true;
#endif
}
