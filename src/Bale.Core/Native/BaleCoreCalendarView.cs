using System.Runtime.InteropServices;
using Bale.Core.Browse;

namespace Bale.Core.Native;

// Calendar day-view state (native/bale-core/src/calendar_view.rs and abi_calendar_view.rs). Dates cross as day numbers;
// int.MinValue answers for a date outside DateOnly's range, which DateOnly.FromDayNumber rejects as AddDays did.

[StructLayout(LayoutKind.Sequential)]
internal struct NativeCalendarStripCell
{
    public double Opacity;
    public int Day;
    private int _pad;
}

[StructLayout(LayoutKind.Sequential)]
internal struct NativeCalendarMonthRange
{
    public int Start;
    public int End;
}

[StructLayout(LayoutKind.Sequential)]
internal struct NativeCalendarPickerCell
{
    public int Day;
    public byte Dim;
    public byte Origin;
    public byte Today;
    private byte _pad;
}

internal static unsafe class BaleCoreCalendarView
{
    private const string Library = "bale_native";
    private const int PickerCapacity = CalendarDayViewState.PickerWeeks * CalendarDayViewState.StripCount;

    public static DateOnly Move(DateOnly date, int direction, bool week)
    {
        BaleCoreNative.EnsureLoaded();
        return DateOnly.FromDayNumber(bale_core_calendar_move(date.DayNumber, direction, Convert.ToByte(week)));
    }

    public static DateOnly Page(DateOnly shown, CalendarPickerLevel level, int direction)
    {
        BaleCoreNative.EnsureLoaded();
        return DateOnly.FromDayNumber(bale_core_calendar_page(shown.DayNumber, (int)level, direction));
    }

    public static CalendarMonthRange Month(DateOnly date)
    {
        BaleCoreNative.EnsureLoaded();
        var range = bale_core_calendar_month(date.DayNumber);
        return new(DateOnly.FromDayNumber(range.Start), DateOnly.FromDayNumber(range.End));
    }

    public static bool IsPickerOrigin(DateOnly date, DateOnly origin, CalendarPickerLevel level)
    {
        BaleCoreNative.EnsureLoaded();
        return bale_core_calendar_is_picker_origin(date.DayNumber, origin.DayNumber, (int)level) != 0;
    }

    public static CalendarStripCell[] Strip(DateOnly selected)
    {
        BaleCoreNative.EnsureLoaded();
        var cells = stackalloc NativeCalendarStripCell[CalendarDayViewState.StripCount];
        var result = new CalendarStripCell[Count(bale_core_calendar_strip(selected.DayNumber, cells, CalendarDayViewState.StripCount))];
        for (int i = 0; i < result.Length; i++) result[i] = new(DateOnly.FromDayNumber(cells[i].Day), cells[i].Opacity);
        return result;
    }

    public static DateOnly[] RequestMonths(DateOnly selected)
    {
        BaleCoreNative.EnsureLoaded();
        var days = stackalloc int[CalendarDayViewState.StripCount + 1];
        return Dates(days, bale_core_calendar_request_months(selected.DayNumber, days, CalendarDayViewState.StripCount + 1));
    }

    public static DateOnly[] CacheMonths(DateOnly selected)
    {
        BaleCoreNative.EnsureLoaded();
        var days = stackalloc int[3];
        return Dates(days, bale_core_calendar_cache_months(selected.DayNumber, days, 3));
    }

    /// <summary>The picker's cells; a day inside the shown month asks <paramref name="hasRelease"/> for its mark.</summary>
    public static CalendarPickerCell[] Picker(DateOnly shown, CalendarPickerLevel level, DateOnly today, Func<DateOnly, bool> hasRelease)
    {
        BaleCoreNative.EnsureLoaded();
        var cells = stackalloc NativeCalendarPickerCell[PickerCapacity];
        var result = new CalendarPickerCell[Count(bale_core_calendar_picker(shown.DayNumber, (int)level, today.DayNumber, cells, PickerCapacity))];
        for (int i = 0; i < result.Length; i++)
        {
            var date = DateOnly.FromDayNumber(cells[i].Day);
            bool dim = cells[i].Dim != 0;
            result[i] = new(date, dim, cells[i].Origin != 0, cells[i].Today != 0,
                level == CalendarPickerLevel.Days && !dim && hasRelease(date));
        }
        return result;
    }

    public static int PickerEntry(IReadOnlyList<CalendarPickerCell> cells, DateOnly shown, CalendarPickerLevel level)
    {
        BaleCoreNative.EnsureLoaded();
        var days = DayNumbers(cells);
        fixed (int* pointer = days)
            return bale_core_calendar_picker_entry(pointer, (nuint)days.Length, shown.DayNumber, (int)level);
    }

    public static int ClosestPickerCell(IReadOnlyList<CalendarPickerCell> cells, int index, int columns)
    {
        BaleCoreNative.EnsureLoaded();
        var days = DayNumbers(cells);
        fixed (int* pointer = days)
        {
            int closest = bale_core_calendar_closest_picker_cell(pointer, (nuint)days.Length, index, columns);
            return closest >= 0 ? closest : throw new InvalidOperationException("The picker has no selectable cell.");
        }
    }

    private static int[] DayNumbers(IReadOnlyList<CalendarPickerCell> cells)
    {
        var days = new int[cells.Count];
        for (int i = 0; i < days.Length; i++) days[i] = cells[i].Date.DayNumber;
        return days;
    }

    private static DateOnly[] Dates(int* days, int count)
    {
        var dates = new DateOnly[Count(count)];
        for (int i = 0; i < dates.Length; i++) dates[i] = DateOnly.FromDayNumber(days[i]);
        return dates;
    }

    private static int Count(int count) =>
        count >= 0 ? count : throw new ArgumentOutOfRangeException(nameof(count), "The calendar dates leave DateOnly's range.");

    [DllImport(Library, ExactSpelling = true)] private static extern int bale_core_calendar_move(int day, int direction, byte week);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_core_calendar_page(int shown, int level, int direction);
    [DllImport(Library, ExactSpelling = true)] private static extern NativeCalendarMonthRange bale_core_calendar_month(int day);
    [DllImport(Library, ExactSpelling = true)] private static extern byte bale_core_calendar_is_picker_origin(int day, int origin, int level);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_core_calendar_strip(int selected, NativeCalendarStripCell* output, nuint capacity);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_core_calendar_request_months(int selected, int* output, nuint capacity);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_core_calendar_cache_months(int selected, int* output, nuint capacity);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_core_calendar_picker(int shown, int level, int today, NativeCalendarPickerCell* output, nuint capacity);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_core_calendar_picker_entry(int* days, nuint length, int shown, int level);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_core_calendar_closest_picker_cell(int* days, nuint length, int index, int columns);
}
