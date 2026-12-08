#if DEBUG_SERVER
using Bale.Core.Browse;
using Bale.Core.Layout;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.UI.Xaml;
using Check = Bale.Core.Layout.LayoutCheck;

namespace Bale.Xbox;

public sealed partial class BrowsePage
{
    /// <summary>Home, a library landing or For You, for bale-debug.sh layout-check.</summary>
    internal LayoutCheckPage DebugLayoutCheckPage =>
        _forYou ? LayoutCheckPage.ForYou : _libraryId is null ? LayoutCheckPage.Home : LayoutCheckPage.Library;

    /// <summary>
    /// The landing elements layout-check measures (DebugServer.LayoutCheck.cs). The first row is the shown rail that holds
    /// focus or sits nearest the first-row line, not the first in tree order: rails scrolled above the viewport stay in the
    /// tree. The following one is the nearest rail below it. Null outside layout v2 or before a rail shows.
    /// </summary>
    internal DebugLayoutCheckParts? DebugLayoutCheckParts(LayoutCheckPage page)
    {
        var rails = DebugServer.Descendants(Rows).OfType<MediaRail>()
            .Where(rail => rail.Visibility == Visibility.Visible).ToList();
        var headings = rails.Select(rail => DebugServer.Named(rail, "HeaderTitle")).ToList();
        var candidates = rails.Select((rail, i) => DebugServer.RowCandidate(rail.Title ?? "row", rail, headings[i], rail)).ToList();
        var pick = Check.PickRows(LayoutV2.Tokens, candidates);
        if (pick.First < 0) return null;
        var first = rails[pick.First];
        var shape = first.DataContext is RowView { Row.Shape: CardShape.Landscape } ? LayoutCardShape.Wide : LayoutCardShape.Poster;
        var next = pick.Following < 0 ? null : rails[pick.Following];
        return new(page, headings[pick.First], first, shape, next, next is null ? null : candidates[pick.Following].Name);
    }
}
#endif
