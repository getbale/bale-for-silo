using Bale.Core.Browse;
using Bale.Core.Layout;

namespace Bale.Core.Tests;

public class CalendarDayViewStateTests
{
    [Fact]
    public void KeepsTheSelectedDayCenteredAndFadesContinuations()
    {
        var day = new DateOnly(2026, 12, 1);
        var strip = CalendarDayViewState.Strip(day);
        Assert.Equal(Enumerable.Range(-3, 7).Select(day.AddDays), strip.Select(cell => cell.Date));
        Assert.Equal(new[] { .35, .70, 1, 1, 1, .70, .35 }, strip.Select(cell => cell.Opacity));
        Assert.Equal(day.AddDays(1), CalendarDayViewState.Move(day, 1));
        Assert.Equal(day.AddDays(-7), CalendarDayViewState.Move(day, -1, week: true));
        Assert.Equal(CalendarDayViewState.First, CalendarDayViewState.Move(CalendarDayViewState.First, -1));
        Assert.Equal(CalendarDayViewState.Last.AddDays(-1),
            CalendarDayViewState.Move(CalendarDayViewState.Last.AddDays(-1), 1, week: true));
    }

    [Fact]
    public void LoadsMonthsIntersectingTheStripAndKeepsOnlyImmediateNeighbors()
    {
        var day = new DateOnly(2028, 2, 28);
        Assert.Equal(new DateOnly(2028, 2, 29), CalendarDayViewState.Month(day).End);
        Assert.Equal(new[] { new DateOnly(2028, 2, 1), new DateOnly(2028, 3, 1) },
            CalendarDayViewState.RequestMonths(day));
        Assert.Equal(new[] { new DateOnly(2028, 1, 1), new DateOnly(2028, 2, 1), new DateOnly(2028, 3, 1) },
            CalendarDayViewState.CacheMonths(day));
        Assert.Equal(new[] { CalendarDayViewState.First }, CalendarDayViewState.RequestMonths(CalendarDayViewState.First));
    }

    [Fact]
    public void PickerUsesCompleteMondayFirstWeeksAndIndependentMarks()
    {
        var day = new DateOnly(2026, 12, 5);
        var days = CalendarDayViewState.Picker(day, CalendarPickerLevel.Days, day, _ => true);
        Assert.Equal(42, days.Count);
        Assert.Equal(DayOfWeek.Monday, days[0].Date.DayOfWeek);
        Assert.True(days[0].Dim);
        Assert.False(days[0].Release);
        Assert.Contains(days, cell => cell.Today && cell.Release && !cell.Origin);
        var months = CalendarDayViewState.Picker(day, CalendarPickerLevel.Months, day, _ => true);
        Assert.Single(months, cell => cell.Origin && cell.Date.Month == 12);
        var years = CalendarDayViewState.Picker(day, CalendarPickerLevel.Years, day, _ => true);
        Assert.Equal(2019, years[0].Date.Year);
        Assert.True(years[0].Dim && years[^1].Dim);
        Assert.Single(years, cell => cell.Origin && cell.Date.Year == 2026);
        Assert.Equal(day.AddYears(-10), CalendarDayViewState.Page(day, CalendarPickerLevel.Years, -1));
    }

    [Fact]
    public void PickerEntersOnSelectionAndKeepsTheColumnAtTheDateBoundaries()
    {
        var shown = new DateOnly(2100, 12, 20);
        var days = CalendarDayViewState.Picker(shown, CalendarPickerLevel.Days, shown, _ => false);
        Assert.Equal(shown, days[CalendarDayViewState.PickerEntry(days, shown, CalendarPickerLevel.Days)].Date);
        var overflow = days.Count - 1;
        var valid = CalendarDayViewState.ClosestPickerCell(days, overflow, CalendarDayViewState.StripCount);
        Assert.Equal(overflow % CalendarDayViewState.StripCount, valid % CalendarDayViewState.StripCount);
        Assert.True(CalendarDayViewState.Contains(days[valid].Date));

        var months = CalendarDayViewState.Picker(shown, CalendarPickerLevel.Months, shown, _ => false);
        Assert.Equal(11, CalendarDayViewState.PickerEntry(months, shown, CalendarPickerLevel.Months));
        Assert.True(CalendarDayViewState.IsPickerOrigin(months[11].Date, shown, CalendarPickerLevel.Months));
        Assert.False(CalendarDayViewState.IsPickerOrigin(new DateOnly(2099, 12, 1), shown, CalendarPickerLevel.Months));
    }

    [Fact]
    public void XboxGeometryMatchesTheApprovedMock()
    {
        var layout = new LayoutTokens(LayoutPlatform.Xbox);
        Assert.Equal(71, layout.CalendarHeaderTop);
        Assert.Equal(107, layout.CalendarStripTop);
        Assert.Equal(167, layout.CalendarGridTop);
        Assert.Equal(52, layout.CalendarDayWidth);
        Assert.Equal(36, layout.CalendarDayHeight);
        Assert.Equal(292, layout.CalendarPickerWidth);
    }

    [Fact]
    public void AccentTextLightensDarkColorsFurtherThanTheMark()
    {
        Assert.True(AccentMark.TextFromServerColor("#000") > AccentMark.FromServerColor("#000"));
        Assert.Equal(0xFFFFFFFFu, AccentMark.TextFromServerColor("#fff"));
        Assert.Equal(AccentMark.TextFromServerColor(null), AccentMark.TextFromServerColor("invalid"));
    }
}
