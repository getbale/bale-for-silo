using Bale.Core.Browse;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Windows.Foundation;

namespace Bale.Xbox;

public sealed partial class CalendarPage
{
    private static readonly CalendarFilter[] Filters = [CalendarFilter.Following, CalendarFilter.Trending, CalendarFilter.All];

    private void ConfigureFilter()
    {
        FilterMenu.UseRust = true;
        FilterMenu.Dismissed += CloseFilter;
        UpdateFilterLabel();
    }

    private void UpdateFilterLabel() => _filterLabel = CalendarLocale.Filter(_filter, UiCulture);

    /// <summary>The filter menu, below the filter button Rust drew at <paramref name="button"/> (epx on the page).</summary>
    private void OpenFilter(Rect button)
    {
        var rows = Filters.Select(filter => new OverlayMenuRow(CalendarLocale.Filter(filter, UiCulture),
            () => ChooseFilter(filter), Selected: filter == _filter)).ToArray();
        FilterMenu.Show(null, rows, () =>
        {
            var point = Root.TransformToVisual(FilterMenu).TransformPoint(new Point(button.X, button.Y));
            return new Rect(point.X, point.Y, button.Width, button.Height);
        }, initialRow: Array.IndexOf(Filters, _filter), belowAnchor: true);
    }

    private void CloseFilter()
    {
        FilterMenu.Hide();
        FocusRust(RustFilter);
    }

    private void ChooseFilter(CalendarFilter filter)
    {
        _filter = filter;
        AppSettings.CalendarFilter = CalendarFilters.Preference(filter);
        var previous = _months.Keys.ToArray();
        ResetMonths();
        UpdateFilterLabel();
        UpdateStrip();
        // Once the button has its new name: that is what Narrator reads as focus returns to it.
        CloseFilter();
        _ = LoadDayAsync(previous);
    }
}
