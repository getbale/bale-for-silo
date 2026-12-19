using Bale.Core.Native;

namespace Bale.Core.Browse;

public readonly record struct CalendarStripCell(DateOnly Date, double Opacity);
public readonly record struct CalendarMonthRange(DateOnly Start, DateOnly End);
public readonly record struct CalendarPickerCell(DateOnly Date, bool Dim, bool Origin, bool Today, bool Release);

public enum CalendarPickerLevel { Days, Months, Years }

/// <summary>Selection, month windows and picker cells for the provisional Calendar day view
/// (native/bale-core/src/calendar_view.rs).</summary>
public static class CalendarDayViewState
{
    public static DateOnly First { get; } = new(1900, 1, 1);
    public static DateOnly Last { get; } = new(2100, 12, 31);
    public const int StripCount = 7;
    public const int StripCenter = StripCount / 2;
    /// <summary>The weeks on the picker's days level, whatever the month needs.</summary>
    public const int PickerWeeks = 6;
    public const double DimOpacity = 0.35;

    public static bool Contains(DateOnly date) => date >= First && date <= Last;

    public static DateOnly Move(DateOnly date, int direction, bool week = false) =>
        BaleCoreCalendarView.Move(date, direction, week);

    public static IReadOnlyList<CalendarStripCell> Strip(DateOnly selected) => BaleCoreCalendarView.Strip(selected);

    public static CalendarMonthRange Month(DateOnly date) => BaleCoreCalendarView.Month(date);

    public static IReadOnlyList<DateOnly> RequestMonths(DateOnly selected) => BaleCoreCalendarView.RequestMonths(selected);

    public static IReadOnlyList<DateOnly> CacheMonths(DateOnly selected) => BaleCoreCalendarView.CacheMonths(selected);

    public static int Columns(CalendarPickerLevel level) => level == CalendarPickerLevel.Days ? StripCount : 3;

    public static bool IsPickerOrigin(DateOnly date, DateOnly origin, CalendarPickerLevel level) =>
        BaleCoreCalendarView.IsPickerOrigin(date, origin, level);

    public static int PickerEntry(IReadOnlyList<CalendarPickerCell> cells, DateOnly shown, CalendarPickerLevel level) =>
        BaleCoreCalendarView.PickerEntry(cells, shown, level);

    public static int ClosestPickerCell(IReadOnlyList<CalendarPickerCell> cells, int index, int columns) =>
        BaleCoreCalendarView.ClosestPickerCell(cells, index, columns);

    public static DateOnly Page(DateOnly shown, CalendarPickerLevel level, int direction) =>
        BaleCoreCalendarView.Page(shown, level, direction);

    public static IReadOnlyList<CalendarPickerCell> Picker(DateOnly shown, CalendarPickerLevel level,
        DateOnly today, Func<DateOnly, bool> hasRelease) => BaleCoreCalendarView.Picker(shown, level, today, hasRelease);
}
