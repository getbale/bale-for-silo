using Bale.Core.Browse;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.UI.Xaml;

namespace Bale.Xbox;

public sealed partial class CatalogGridPage
{
    private int _focusGeneration;

    internal FocusRoute? RouteGridFocus(DependencyObject? source, XamlFocusRouter.Input input, XamlFocusRouter.Binding? shellTab = null)
    {
        if (input.Key == FocusInput.Back && shellTab is not null && !_cardMenu.IsOpen && _libraryOverlay?.IsOpen != true)
            return null;

        var cards = XamlFocusRouter.GridZone("catalog-cards", _grid, _lastFocusedIndex);
        var headers = new List<XamlFocusRouter.Binding>();
        if (shellTab is not null) headers.Add(shellTab);
        if (Cards.Visibility == Visibility.Visible)
        {
            if (_personalMediaRail is { } mediaKinds && PersonalMediaKinds.Visibility == Visibility.Visible)
            {
                var kinds = XamlFocusRouter.RailZone("media-kinds", mediaKinds,
                    selected: _librarySource?.Query.MediaType == "series" ? PersonalTvShows : PersonalMovies);
                headers.Add(ScrollHeaderOnEntry(kinds with { Zone = kinds.Zone with { EntryRule = FocusEntryRule.Selected } }));
            }
            if (_libraryToolbar is { IsEnabled: true } toolbar)
                headers.Add(ScrollHeaderOnEntry(toolbar.RouterControls()));
        }

        var state = ErrorPanel.Visibility == Visibility.Visible
            ? XamlFocusRouter.Controls("catalog-error", [RetryButton, ErrorClearFiltersButton], layout: FocusZoneLayout.Vertical)
            : EmptyState.RouterAction();
        var retry = MoreErrorPanel.Visibility == Visibility.Visible && Cards.Visibility == Visibility.Visible
            ? XamlFocusRouter.Controls("catalog-retry", [MoreRetryButton]) : null;
        XamlFocusRouter.Binding? alphabet = null;
        if (_libraryOverlay is { CanChooseLetter: true, IsOpen: false }
            && cards.Locate(source) is { } departureCard)
        {
            // The named edge opens the same column as the toolbar under PM-Grid-3.
            alphabet = new XamlFocusRouter.Binding(new FocusZone(FocusMap.GridAlphabet, 1), _ => null,
                (_, _, _) => OpenAlignedAlphabet(departureCard));
        }

        List<XamlFocusRouter.Binding> bindings = [.. headers, cards];
        if (state is not null) bindings.Add(state);
        if (retry is not null) bindings.Add(retry);
        if (alphabet is not null) bindings.Add(alphabet);
        var map = FocusMap.Grid(headers.Select(binding => binding.Zone), cards.Zone, state?.Zone, retry?.Zone,
            alphabet?.Zone, _libraryAlphabetReturnIndex);

        FocusRoute? route;
        if (_libraryOverlay is { } library && library.RouterPanel() is { } panel)
        {
            route = XamlFocusRouter.Apply(map with { Overlay = new FocusOverlay(panel.Zone) }, bindings, source, input, panel,
                closeOverlay: () => library.OnBack(), onDirection: CancelRouterFocus,
                namedEdge: edge =>
                {
                    if (edge == LibraryBrowseOverlay.FacetBack) library.ReturnToFacets();
                    else if (edge == LibraryBrowseOverlay.AlphabetBack) library.CloseAlphabet();
                });
        }
        else
        {
            route = XamlFocusRouter.ApplyGrid(map, bindings, source, input, _cardMenu,
                new(cards.Zone.Id, CardIndex(_cardMenu.RouterOpener)), CancelRouterFocus);
        }
        if (route is not null || !XamlFocusRouter.Within(source, this)) return route;

        // A non-card part of the scroller has no spatial focus neighbours.
        CancelRouterFocus();
        return new FocusRoute(FocusRouteKind.Stop);
    }

    private XamlFocusRouter.Binding ScrollHeaderOnEntry(XamlFocusRouter.Binding header) => header with
    {
        Move = (index, sameZone, input) =>
        {
            header.Move(index, sameZone, input);
            if (!sameZone) _grid.Scroller?.ChangeView(null, 0, null, true);
        },
    };

    private int CardIndex(object? item)
    {
        var index = item is CardView view ? _cards.IndexOf(view) : -1;
        return index >= 0 ? index : _lastFocusedIndex;
    }

    private void RestoreCardMenuFocus(object item)
    {
        if (!_active) return;
        if (_grid.Count > 0) FocusAt(Math.Clamp(CardIndex(item), 0, _grid.Count - 1));
        else if (ErrorPanel.Visibility == Visibility.Visible)
            RestoreWhenReady(ErrorPanel, () => RetryButton.Focus(FocusState.Programmatic));
        else if (EmptyState.OffersClearFilters)
            RestoreWhenReady(EmptyState, EmptyState.FocusClearFilters);
        else RestoreFocus();
    }

    private void CancelRouterFocus()
    {
        _focusGeneration++;
        _grid.CancelFocus();
    }

    private void RestoreWhenReady(FrameworkElement owner, Func<bool> focus)
    {
        var generation = ++_focusGeneration;
        FocusRetry.Until(owner, () => !_active || generation != _focusGeneration || focus());
    }
}
