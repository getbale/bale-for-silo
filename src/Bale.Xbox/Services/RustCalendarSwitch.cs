#if DEBUG_SERVER
using Windows.Storage;
#endif

namespace Bale.Xbox.Services;

/// <summary>
/// The debug switch `rust-calendar` (docs/debug-tools.md): the Calendar's header (the month button, the filter and
/// the day strip) and the selected day's grid are drawn by native/bale-ui; CalendarPage keeps the picker, the filter
/// menu, the data and every action. Kept in local settings across starts. On by default.
/// </summary>
internal static class RustCalendarSwitch
{
#if DEBUG_SERVER
    private const string Key = "debug.rustCalendar";

    internal static bool Enabled
    {
        get => !ApplicationData.Current.LocalSettings.Values.TryGetValue(Key, out var value) || value is not false;
        set => ApplicationData.Current.LocalSettings.Values[Key] = value;
    }
#else
    internal static bool Enabled => true;
#endif
}
