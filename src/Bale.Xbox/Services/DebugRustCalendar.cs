#if DEBUG_SERVER
using Windows.Storage;

namespace Bale.Xbox.Services;

/// <summary>
/// The debug switch `rust-calendar` (docs/debug-tools.md): the Calendar's header (the month button, the filter and
/// the day strip) is drawn by native/bale-ui; CalendarPage keeps the day grid, the picker, the filter menu, the data and
/// every action. Kept in local settings across starts; off by default.
/// </summary>
internal static class DebugRustCalendar
{
    private const string Key = "debug.rustCalendar";

    internal static bool Enabled
    {
        get => ApplicationData.Current.LocalSettings.Values.TryGetValue(Key, out var value) && value is true;
        set => ApplicationData.Current.LocalSettings.Values[Key] = value;
    }
}
#endif
