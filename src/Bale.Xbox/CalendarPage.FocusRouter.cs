using Bale.Core.Browse;
using Bale.Xbox.Services;
using Windows.UI.Xaml;

namespace Bale.Xbox;

public sealed partial class CalendarPage
{
    /// <summary>Whether <paramref name="source"/> is in the page's failure state (its Retry).</summary>
    internal bool FailureOwnsFocus(DependencyObject? source) =>
        _failure.IsShown && source is not null && XamlFocusRouter.Within(source, Root);

    internal bool RouteShoulder(int direction)
    {
        if (IsPickerOpen)
        {
            PagePicker(direction);
            return true;
        }
        if (FilterMenu.IsOpen || _rustCardMenu?.IsOpen == true || !RustStripFocused) return false;
        SelectDay(CalendarDayViewState.Move(_selectedDay, direction, week: true), dwell: true);
        return true;
    }
}
