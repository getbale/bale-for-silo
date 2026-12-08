using Bale.Core.Browse;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Media;

namespace Bale.Xbox;

public sealed partial class LibraryCollectionsPage
{
    internal FocusRoute? RouteGridFocus(DependencyObject? source, XamlFocusRouter.Input input, XamlFocusRouter.Binding? shellTab = null)
    {
        var cards = new XamlFocusRouter.Binding(
            new FocusZone("collections", _cards.Count, FocusEntryRule.Remembered, FocusZoneLayout.Grid, _grid.ColumnCount)
            {
                GridRowStarts = _grid.FocusRowStarts,
                Remembered = _cards.Count > 0 ? RememberedCollection() : null,
            },
            CollectionAtSource, (index, _, request) => FocusAt(index, () => request.StillCurrent));
        XamlFocusRouter.Binding[] headers = shellTab is null ? [] : [shellTab];
        var error = ErrorPanel.Visibility == Visibility.Visible
            ? XamlFocusRouter.Controls("collections-retry", [RetryButton]) : null;
        List<XamlFocusRouter.Binding> bindings = [.. headers, cards];
        if (error is not null) bindings.Add(error);

        var map = FocusMap.Grid(headers.Select(binding => binding.Zone), cards.Zone, stateActions: error?.Zone);
        var route = XamlFocusRouter.Apply(map, bindings, source, input, onDirection: () => _focusGeneration++);
        return route ?? (XamlFocusRouter.Within(source, this) ? new FocusRoute(FocusRouteKind.Stop) : null);
    }

    private int RememberedCollection()
    {
        var index = _cards.FindIndex(card => card.Card.ContentId == _entry.LastFocusedId);
        return index >= 0 ? index : Math.Clamp(_entry.LastFocusedIndex, 0, _cards.Count - 1);
    }

    private int? CollectionAtSource(DependencyObject? source)
    {
        for (var node = source; node is not null && !ReferenceEquals(node, Rows); node = VisualTreeHelper.GetParent(node))
            if (node is ContentControl { Content: CardView card } && _cells.TryGetValue(card, out var cell)) return cell.Index;
        return null;
    }
}
