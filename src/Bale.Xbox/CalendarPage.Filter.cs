using Bale.Core.Browse;
using Bale.Core.Layout;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Windows.Foundation;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Media;
using Windows.UI.Xaml.Shapes;

namespace Bale.Xbox;

public sealed partial class CalendarPage
{
    private static readonly CalendarFilter[] Filters = [CalendarFilter.Following, CalendarFilter.Trending, CalendarFilter.All];

    private void ConfigureFilter()
    {
        var width = Tokens.CalendarTriangleWidth;
        var height = Tokens.CalendarTriangleHeight;
        var triangle = new Polygon
        {
            Points = new PointCollection { new(0, 0), new(width, 0), new(width / 2, height) },
            Fill = LayoutV2.White,
            VerticalAlignment = VerticalAlignment.Center,
            RenderTransform = new TranslateTransform { Y = Tokens.CalendarTriangleOffset },
            Opacity = LayoutColors.PillLabelOpacity,
        };
        FilterButton.Content = HeaderContent(_filterLabel, triangle);
        StylePill(FilterButton, _filterLabel);
        FilterButton.Padding = HeaderPadding;
        FilterButton.MaxWidth = Tokens.ContentWidth / 2 - Tokens.GapMedium;
        FilterButton.GotFocus += (_, _) => triangle.Opacity = 1;
        FilterButton.LostFocus += (_, _) => triangle.Opacity = LayoutColors.PillLabelOpacity;
        FilterMenu.Dismissed += CloseFilter;
        UpdateFilterLabel();
    }

    private void UpdateFilterLabel()
    {
        _filterLabel.Text = CalendarLocale.Filter(_filter, UiCulture);
        Windows.UI.Xaml.Automation.AutomationProperties.SetName(FilterButton, _filterLabel.Text);
    }

    private void OnFilterClick(object sender, RoutedEventArgs e)
    {
        var rows = Filters.Select(filter => new OverlayMenuRow(CalendarLocale.Filter(filter, UiCulture),
            () => ChooseFilter(filter), Selected: filter == _filter)).ToArray();
#if DEBUG_SERVER
        FilterMenu.UseRust = DebugRustCalendar.Enabled;
#endif
        FilterMenu.Show(null, rows, () =>
        {
            var point = FilterButton.TransformToVisual(FilterMenu).TransformPoint(new Point());
            return new Rect(point.X, point.Y, FilterButton.ActualWidth, FilterButton.ActualHeight);
        }, initialRow: Array.IndexOf(Filters, _filter), belowAnchor: true);
    }

    private void CloseFilter()
    {
        FilterMenu.Hide();
        FilterButton.Focus(FocusState.Programmatic);
    }

    private void ChooseFilter(CalendarFilter filter)
    {
        CloseFilter();
        _filter = filter;
        AppSettings.CalendarFilter = CalendarFilters.Preference(filter);
        var previous = _months.Keys.ToArray();
        ResetMonths();
        _refreshCards = true;
        UpdateFilterLabel();
        UpdateStrip();
        _ = LoadDayAsync(previous);
    }
}
