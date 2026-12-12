using Bale.Core.Browse;
using Bale.Xbox.Services;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox;

public sealed partial class CalendarPage
{
    internal XamlFocusRouter.Binding? RouterCardOverlay => _cardMenu.RouterOverlay();

    internal (FocusMap Map, IReadOnlyList<XamlFocusRouter.Binding> Bindings) RouterMap(
        XamlFocusRouter.Binding topBar, DependencyObject? source)
    {
        var header = XamlFocusRouter.Controls("calendar-header", [MonthButton, FilterButton]);
        var strip = new XamlFocusRouter.Binding(new(FocusMap.CalendarDates, CalendarDayViewState.StripCount)
            {
                EntryRule = FocusEntryRule.Selected,
                Selected = CalendarDayViewState.StripCenter,
            },
            element => XamlFocusRouter.Within(element, DayStrip) ? CalendarDayViewState.StripCenter : null,
            (index, sameZone, _) =>
            {
                if (sameZone)
                    SelectDay(CalendarDayViewState.Move(_selectedDay, index - CalendarDayViewState.StripCenter), dwell: true);
                else
                    FocusContent();
            });
        var grid = XamlFocusRouter.GridZone(CalendarFocus.DayZone(_selectedDay), _grid, remembered: null);
        var retry = XamlFocusRouter.Controls(FocusMap.CalendarStateActions,
            LoadError.Visibility == Visibility.Visible && StateArea.Visibility == Visibility.Visible
                ? new Control[] { RetryButton } : Array.Empty<Control>());
        var map = FocusMap.Calendar(topBar.Zone, header.Zone, strip.Zone, grid.Zone, retry.Zone);
        if (grid.Locate(source) is not null)
            map = map with { BackZone = FocusMap.CalendarDates };
        return (map, new[] { topBar, header, strip, grid, retry });
    }

    internal bool TryEnterPendingDay(DependencyObject? source)
    {
        if (_dayDwellUntil is null || !XamlFocusRouter.Within(source, DayStrip)) return false;
        _grid.CancelFocus();
        _ = LoadDayAsync(enterGrid: true);
        return true;
    }

    internal void RouterCancelPendingFocus() => _grid.CancelFocus();

    internal bool RouteShoulder(int direction)
    {
        if (PickerOverlay.Visibility == Visibility.Visible)
        {
            PagePicker(direction);
            return true;
        }
        var onStrip = XamlFocusRouter.Within(FocusManager.GetFocusedElement() as DependencyObject, DayStrip);
#if DEBUG_SERVER
        onStrip |= RustStripFocused;
#endif
        if (FilterMenu.IsOpen || _cardMenu.IsOpen || !onStrip) return false;
        SelectDay(CalendarDayViewState.Move(_selectedDay, direction, week: true), dwell: true);
        return true;
    }
}
