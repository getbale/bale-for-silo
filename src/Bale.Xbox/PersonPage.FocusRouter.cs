using Bale.Core.Browse;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.UI.Xaml;

namespace Bale.Xbox;

public sealed partial class PersonPage
{
    internal FocusRoute? RouteGridFocus(DependencyObject? source, XamlFocusRouter.Input input)
    {
        // As in Detail, the reader handles directions for text scrolling and Back returns to its opener.
        if (BiographyReader.IsOpen)
            return input.Key == FocusInput.Back && BiographyReader.Dismiss()
                ? new FocusRoute(FocusRouteKind.CloseOverlay) : null;

        // The selected filter is the entry focus stop. The v2 bio is reachable above that row.
        var filters = XamlFocusRouter.RailZone("works-filters", _filterRail,
            selected: _filters.FirstOrDefault(filter => filter.Selected));
        if (Works.Visibility != Visibility.Visible) filters = filters with { Zone = filters.Zone with { Count = 0 } };
        var cards = XamlFocusRouter.GridZone("works-cards", _works, _lastFocusedIndex) with
        {
            Move = (index, _, request) => FocusWorkAt(index, () => request.StillCurrent, animate: true),
        };
        var profileError = ErrorPanel.Visibility == Visibility.Visible
            ? XamlFocusRouter.Controls("profile-retry", [RetryButton]) : null;
        var retry = Works.Visibility == Visibility.Visible && WorksRetryButton.Visibility == Visibility.Visible
            ? XamlFocusRouter.Controls("works-retry", [WorksRetryButton]) : null;
        if (retry is not null && cards.Zone.Count > 0)
            retry = retry with { Zone = retry.Zone with { Up = FocusEdge.Named(cards.Zone.Id, cards.Zone.Count - 1) } };
        var bio = _bioButton is { Visibility: Visibility.Visible } button && Works.Visibility == Visibility.Visible
            ? XamlFocusRouter.Controls(FocusMap.Synopsis, [button], focus: _ => RestoreBiographyFocus()) : null;
        List<FocusZone> headers = [];
        if (bio is not null) headers.Add(bio.Zone);
        headers.Add(filters.Zone with { EntryRule = FocusEntryRule.Selected });
        var map = FocusMap.Grid(headers, cards.Zone, stateActions: profileError?.Zone, retryFooter: retry?.Zone);

        List<XamlFocusRouter.Binding> bindings = [filters, cards];
        if (bio is not null) bindings.Add(bio);
        if (profileError is not null) bindings.Add(profileError);
        if (retry is not null) bindings.Add(retry);
        var route = XamlFocusRouter.ApplyGrid(map, bindings, source, input, _cardMenu,
            new(cards.Zone.Id, CardIndex(_cardMenu.RouterOpener)), CancelRouterFocus);
        if (route is { Kind: FocusRouteKind.Stop } && input.Key == FocusInput.Up && filters.Locate(source) is not null)
            _works.Scroller?.ChangeView(null, 0, null);
        if (route is not null || !XamlFocusRouter.Within(source, this)) return route;

        CancelRouterFocus();
        return new FocusRoute(FocusRouteKind.Stop);
    }

    private int CardIndex(object? item)
    {
        var index = item is CardView view ? _cards.IndexOf(view) : -1;
        return index >= 0 ? index : _lastFocusedIndex;
    }

    private void RestoreCardMenuFocus(object item)
    {
        if (!_active) return;
        if (_cards.Count > 0) FocusWorkAt(Math.Clamp(CardIndex(item), 0, _cards.Count - 1));
        else RestoreFocus();
    }

    private void CancelRouterFocus()
    {
        _focusGeneration++;
        _works.CancelFocus();
    }
}
