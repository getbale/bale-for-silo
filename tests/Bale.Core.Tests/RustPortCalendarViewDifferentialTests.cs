using Bale.Core.Browse;
using Bale.Core.Tests.Reference;

namespace Bale.Core.Tests;

/// <summary>
/// Differential tests comparing the Rust-backed <see cref="CalendarDayViewState"/> against the C# original in
/// <c>Reference/CalendarDayViewStateReference.cs</c> (slice 23, docs/rust-port.md).
/// </summary>
public class RustPortCalendarViewDifferentialTests
{
    /// <summary>An undefined level follows the original's default arms.</summary>
    private static readonly CalendarPickerLevel[] Levels =
        [CalendarPickerLevel.Days, CalendarPickerLevel.Months, CalendarPickerLevel.Years, (CalendarPickerLevel)7];

    /// <summary>Both ends of the Calendar's range and of DateOnly's, leap days, and month ends, with random days between.</summary>
    private static IEnumerable<DateOnly> Dates(int seed, int count)
    {
        DateOnly[] edges =
        [
            CalendarDayViewState.First, CalendarDayViewState.Last, DateOnly.MinValue, DateOnly.MaxValue,
            new(1900, 2, 28), new(2000, 2, 29), new(2028, 2, 29), new(2100, 2, 28), new(1904, 2, 29), new(2026, 1, 31),
            new(9, 6, 1), new(10, 1, 1), new(9989, 12, 31), new(9990, 1, 1), new(9999, 11, 30),
        ];
        foreach (var edge in edges)
            for (int offset = -45; offset <= 45; offset++)
                if (edge.DayNumber + offset is >= 0 and var number && number <= DateOnly.MaxValue.DayNumber)
                    yield return DateOnly.FromDayNumber(number);
        var random = new Random(seed);
        for (int i = 0; i < count; i++)
            yield return DateOnly.FromDayNumber(random.Next(8) == 0
                ? random.Next(DateOnly.MaxValue.DayNumber + 1)
                : random.Next(CalendarDayViewState.First.DayNumber - 400, CalendarDayViewState.Last.DayNumber + 400));
    }

    /// <summary>The value, or the type of the exception the original throws for dates beyond DateOnly's range.</summary>
    private static object? Outcome<T>(Func<T> call)
    {
        try { return call(); }
        catch (Exception ex) { return ex.GetType(); }
    }

    private static void Same<T>(Func<T> expected, Func<T> actual) => Assert.Equal(Outcome(expected), Outcome(actual));

    [Fact]
    public void SelectionAndMonthWindowsMatchTheReference()
    {
        foreach (var date in Dates(23, 5000))
        {
            foreach (var direction in new[] { int.MinValue, -1, 0, 1, 9 })
            {
                Same(() => ReferenceCalendarDayViewState.Move(date, direction), () => CalendarDayViewState.Move(date, direction));
                Same(() => ReferenceCalendarDayViewState.Move(date, direction, week: true), () => CalendarDayViewState.Move(date, direction, week: true));
                foreach (var level in Levels)
                    Same(() => ReferenceCalendarDayViewState.Page(date, level, direction), () => CalendarDayViewState.Page(date, level, direction));
            }
            Same(() => ReferenceCalendarDayViewState.Strip(date), () => CalendarDayViewState.Strip(date));
            Same(() => ReferenceCalendarDayViewState.Month(date), () => CalendarDayViewState.Month(date));
            Same(() => ReferenceCalendarDayViewState.RequestMonths(date), () => CalendarDayViewState.RequestMonths(date));
            Same(() => ReferenceCalendarDayViewState.CacheMonths(date), () => CalendarDayViewState.CacheMonths(date));
            Assert.Equal(ReferenceCalendarDayViewState.Contains(date), CalendarDayViewState.Contains(date));
        }
    }

    [Fact]
    public void PickerCellsAndTheirReleaseQuestionsMatchTheReference()
    {
        var random = new Random(2323);
        foreach (var shown in Dates(232, 1500))
        {
            var today = random.Next(2) == 0 ? shown : DateOnly.FromDayNumber(Math.Clamp(shown.DayNumber + random.Next(-40, 40), 0, DateOnly.MaxValue.DayNumber));
            foreach (var level in Levels)
            {
                List<DateOnly> expectedAsked = [], actualAsked = [];
                Same(() => ReferenceCalendarDayViewState.Picker(shown, level, today, date => Ask(expectedAsked, date)),
                    () => CalendarDayViewState.Picker(shown, level, today, date => Ask(actualAsked, date)));
                // Beyond DateOnly's range the original may ask about some days before it throws; Rust throws first.
                if (Outcome(() => ReferenceCalendarDayViewState.Picker(shown, level, today, _ => false)) is not Type)
                    Assert.Equal(expectedAsked, actualAsked);
            }
        }

        static bool Ask(List<DateOnly> asked, DateOnly date)
        {
            asked.Add(date);
            return date.DayNumber % 3 == 0;
        }
    }

    [Fact]
    public void PickerFocusMatchesTheReference()
    {
        var random = new Random(232323);
        foreach (var shown in Dates(2, 400))
        {
            foreach (var level in Levels)
            {
                if (Outcome(() => ReferenceCalendarDayViewState.Picker(shown, level, shown, _ => false)) is not IReadOnlyList<CalendarPickerCell> cells) continue;
                var other = cells[random.Next(cells.Count)].Date;
                foreach (var target in new[] { shown, other, CalendarDayViewState.First })
                {
                    Assert.Equal(ReferenceCalendarDayViewState.PickerEntry(cells, target, level), CalendarDayViewState.PickerEntry(cells, target, level));
                    foreach (var cell in cells)
                        Assert.Equal(ReferenceCalendarDayViewState.IsPickerOrigin(cell.Date, target, level), CalendarDayViewState.IsPickerOrigin(cell.Date, target, level));
                }
                int columns = CalendarDayViewState.Columns(level);
                Assert.Equal(ReferenceCalendarDayViewState.Columns(level), columns);
                for (int index = -2; index < cells.Count + 3; index++)
                    Same(() => ReferenceCalendarDayViewState.ClosestPickerCell(cells, index, columns),
                        () => CalendarDayViewState.ClosestPickerCell(cells, index, columns));
            }
        }
        Same(() => ReferenceCalendarDayViewState.ClosestPickerCell([], 0, 7), () => CalendarDayViewState.ClosestPickerCell([], 0, 7));
        Assert.Equal(0, CalendarDayViewState.PickerEntry([], CalendarDayViewState.First, CalendarPickerLevel.Days));
    }
}
