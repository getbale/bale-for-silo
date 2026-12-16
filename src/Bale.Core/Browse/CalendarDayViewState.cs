namespace Bale.Core.Browse;

public readonly record struct CalendarStripCell(DateOnly Date, double Opacity);
public readonly record struct CalendarMonthRange(DateOnly Start, DateOnly End);
public readonly record struct CalendarPickerCell(DateOnly Date, bool Dim, bool Origin, bool Today, bool Release);

public enum CalendarPickerLevel { Days, Months, Years }

/// <summary>Selection, month windows and picker cells for the provisional Calendar day view.</summary>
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

    public static DateOnly Move(DateOnly date, int direction, bool week = false)
    {
        var candidate = date.AddDays(Math.Sign(direction) * (week ? StripCount : 1));
        return Contains(candidate) ? candidate : date;
    }

    public static IReadOnlyList<CalendarStripCell> Strip(DateOnly selected) =>
        Enumerable.Range(-StripCenter, StripCount).Select(offset => new CalendarStripCell(
            selected.AddDays(offset),
            Math.Abs(offset) switch { 3 => DimOpacity, 2 => 0.70, _ => 1 })).ToArray();

    public static CalendarMonthRange Month(DateOnly date)
    {
        var start = new DateOnly(date.Year, date.Month, 1);
        return new(start, start.AddMonths(1).AddDays(-1));
    }

    public static IReadOnlyList<DateOnly> RequestMonths(DateOnly selected) =>
        [Month(selected).Start, .. Strip(selected).Select(cell => cell.Date).Where(Contains)
            .Select(date => Month(date).Start).Where(start => start != Month(selected).Start).Distinct()];

    public static IReadOnlyList<DateOnly> CacheMonths(DateOnly selected)
    {
        var month = Month(selected).Start;
        return Enumerable.Range(-1, 3).Select(month.AddMonths).Where(Contains).ToArray();
    }

    public static int Columns(CalendarPickerLevel level) => level == CalendarPickerLevel.Days ? StripCount : 3;

    public static bool IsPickerOrigin(DateOnly date, DateOnly origin, CalendarPickerLevel level) => level switch
    {
        CalendarPickerLevel.Months => date.Year == origin.Year && date.Month == origin.Month,
        CalendarPickerLevel.Years => date.Year == origin.Year,
        _ => false,
    };

    public static int PickerEntry(IReadOnlyList<CalendarPickerCell> cells, DateOnly shown, CalendarPickerLevel level)
    {
        for (int index = 0; index < cells.Count; index++)
        {
            var date = cells[index].Date;
            if (level switch
                {
                    CalendarPickerLevel.Days => date == shown,
                    CalendarPickerLevel.Months => date.Month == shown.Month,
                    _ => date.Year == shown.Year,
                }) return index;
        }
        return 0;
    }

    public static int ClosestPickerCell(IReadOnlyList<CalendarPickerCell> cells, int index, int columns)
    {
        int column = index % columns;
        return Enumerable.Range(0, cells.Count).Where(i => Contains(cells[i].Date))
            .OrderBy(i => i % columns == column ? 0 : 1)
            .ThenBy(i => Math.Abs(i - index)).First();
    }

    public static DateOnly Page(DateOnly shown, CalendarPickerLevel level, int direction)
    {
        var step = Math.Sign(direction);
        var candidate = level switch
        {
            CalendarPickerLevel.Days => shown.AddMonths(step),
            CalendarPickerLevel.Months => shown.AddYears(step),
            _ => shown.AddYears(step * 10),
        };
        return Contains(candidate) ? candidate : shown;
    }

    public static IReadOnlyList<CalendarPickerCell> Picker(DateOnly shown, CalendarPickerLevel level,
        DateOnly today, Func<DateOnly, bool> hasRelease)
    {
        var month = Month(shown);
        if (level == CalendarPickerLevel.Days)
        {
            int prefix = ((int)month.Start.DayOfWeek + 6) % StripCount;
            return Enumerable.Range(-prefix, PickerWeeks * StripCount).Select(offset =>
            {
                var date = month.Start.AddDays(offset);
                bool outside = date.Month != shown.Month;
                return new CalendarPickerCell(date, outside, false, date == today, !outside && hasRelease(date));
            }).ToArray();
        }

        if (level == CalendarPickerLevel.Months)
            return Enumerable.Range(1, 12).Select(value => new CalendarPickerCell(
                new DateOnly(shown.Year, value, 1), false, value == shown.Month, false, false)).ToArray();

        int decade = shown.Year / 10 * 10;
        return Enumerable.Range(decade - 1, 12).Select(year => new CalendarPickerCell(
            new DateOnly(year, shown.Month, 1), year < decade || year >= decade + 10, year == shown.Year,
            false, false)).ToArray();
    }
}
