using Bale.Core.Browse;

namespace Bale.Core.Tests;

public class GridFocusRouterTests
{
    private static FocusZone Cards(int count, int? remembered = null) =>
        new("cards", count, FocusEntryRule.Remembered, Columns: 6) { Remembered = remembered };
    private static FocusZone Toolbar => new("toolbar", 3) { Remembered = 2 };
    private static FocusRoute Key(FocusMap map, string zone, int item, FocusInput input) =>
        FocusRouter.Route(map, new(zone, item), input);
    private static FocusRoute Move(string zone, int item) => new(FocusRouteKind.Move, new(zone, item));

    // PM-Grid-1, RT-5 and BK-1.3.
    [Fact]
    public void OpensOnSortAndMovesBetweenTheFirstHeaderControlAndRememberedCard()
    {
        var map = FocusMap.Grid([Toolbar], Cards(20, 8));
        Assert.Equal(Move("toolbar", 0), FocusRouter.Route(map, null, FocusInput.Open));
        Assert.Equal(Move("cards", 8), Key(map, "toolbar", 2, FocusInput.Down));
        Assert.Equal(Move("toolbar", 0), Key(map, "cards", 4, FocusInput.Up));

        var returnMap = map with { RememberedContent = new("cards", 8) };
        Assert.Equal(Move("cards", 8), FocusRouter.Route(returnMap, null, FocusInput.Restore));
        Assert.Equal(FocusRouteKind.Pop, Key(map, "cards", 8, FocusInput.Back).Kind);
    }

    // PM-Grid-2 and FR-1 through FR-3.
    [Fact]
    public void OnlyDownIntoTheShortLastRowCanShiftColumns()
    {
        var map = FocusMap.Grid([], Cards(14));
        Assert.Equal(Move("cards", 13), Key(map, "cards", 10, FocusInput.Down));
        Assert.Equal(Move("cards", 13), Key(map, "cards", 7, FocusInput.Down));
        Assert.Equal(Move("cards", 7), Key(map, "cards", 13, FocusInput.Up));
        Assert.Equal(FocusRouteKind.Stop, Key(map, "cards", 13, FocusInput.Down).Kind);
        Assert.Equal(FocusRouteKind.Stop, Key(map, "cards", 13, FocusInput.Right).Kind);
        Assert.Equal(FocusRouteKind.Stop, Key(map, "cards", 12, FocusInput.Left).Kind);
        Assert.Equal(FocusRouteKind.Stop, Key(map, "cards", 3, FocusInput.Up).Kind);
    }

    // PM-Grid-2 also applies to a short shelf row in the middle of the grid.
    [Fact]
    public void SectionedGridClampsDownToShortRowsAndKeepsTheOtherDirectionsExact()
    {
        var map = FocusMap.Grid([Toolbar], Cards(10) with { GridRowStarts = [0, 2, 8] });
        Assert.Equal(Move("cards", 3), Key(map, "cards", 1, FocusInput.Down));
        Assert.Equal(Move("cards", 9), Key(map, "cards", 7, FocusInput.Down));
        Assert.Equal(FocusRouteKind.Stop, Key(map, "cards", 5, FocusInput.Up).Kind);

        var moreGroups = FocusMap.Grid([Toolbar], Cards(12) with { GridRowStarts = [0, 6, 8] });
        Assert.Equal(Move("cards", 7), Key(moreGroups, "cards", 5, FocusInput.Down));
        Assert.Equal(FocusRouteKind.Stop, Key(moreGroups, "cards", 7, FocusInput.Right).Kind);
        Assert.Equal(FocusRouteKind.Stop, Key(moreGroups, "cards", 6, FocusInput.Left).Kind);
        Assert.Equal(Move("cards", 9), Key(moreGroups, "cards", 7, FocusInput.Down));
        Assert.Equal(FocusRouteKind.Stop, Key(moreGroups, "cards", 11, FocusInput.Up).Kind);
        Assert.Equal(FocusRouteKind.Stop, Key(moreGroups, "cards", 11, FocusInput.Down).Kind);
    }

    // PM-Grid-3.
    [Theory]
    [InlineData(null, 0)]
    [InlineData(12, 12)]
    public void AlphabetUsesASelectedLetterOrAllAndReturnsToTheDepartureCard(int? selected, int entry)
    {
        var map = FocusMap.Grid([Toolbar], Cards(14, 2), alphabet: new("alphabet", 28) { Selected = selected },
            alphabetReturn: 11);

        Assert.Equal(FocusEdge.Named(FocusMap.GridAlphabet), map.Zones.Single(zone => zone.Id == "cards").Right);
        Assert.Equal(Move(FocusMap.GridAlphabet, entry), Key(map, "cards", 11, FocusInput.Right));
        Assert.Equal(Move(FocusMap.GridAlphabet, entry), Key(map, "cards", 13, FocusInput.Right));
        Assert.Equal(Move("cards", 11), Key(map, FocusMap.GridAlphabet, 18, FocusInput.Left));
        Assert.Equal(Move("cards", 11), Key(map, "cards", 10, FocusInput.Right));
        Assert.Equal(FocusRouteKind.Stop, Key(map, FocusMap.GridAlphabet, 27, FocusInput.Down).Kind);
    }

    // ST-2 and FR-7.
    [Fact]
    public void RetryAndEmptyActionsRemainReachableAndRemovalUsesTheNeighbour()
    {
        var empty = new FocusZone("empty", 1);
        var retry = new FocusZone("retry", 1);
        var map = FocusMap.Grid([Toolbar], Cards(8, 6), retryFooter: retry);
        Assert.Equal(Move("cards", 7), Key(map, "cards", 3, FocusInput.Down));
        Assert.Equal(Move("retry", 0), Key(map, "cards", 7, FocusInput.Down));
        Assert.Equal(Move("cards", 6), Key(map, "retry", 0, FocusInput.Up));
        Assert.Equal(Move("cards", 4), Key(map, "cards", 4, FocusInput.ItemRemoved));
        Assert.Equal(Move("cards", 7), Key(map, "cards", 8, FocusInput.ItemRemoved));

        var emptyMap = FocusMap.Grid([Toolbar], Cards(0), stateActions: empty, alphabet: new("alphabet", 28));
        Assert.Equal(Move("empty", 0), Key(emptyMap, "cards", 0, FocusInput.ItemRemoved));
        Assert.Equal(Move("empty", 0), Key(emptyMap, "toolbar", 0, FocusInput.Down));
        Assert.Equal(Move("toolbar", 0), Key(emptyMap, "empty", 0, FocusInput.Up));
        Assert.Equal(Move(FocusMap.GridAlphabet, 0), Key(emptyMap, "empty", 0, FocusInput.Right));
        Assert.Equal(Move("empty", 0), Key(emptyMap, FocusMap.GridAlphabet, 10, FocusInput.Left));
    }

    // OV-2, OV-3 and BK-1.
    [Fact]
    public void BackClosesTheCardMenuOntoItsOpenerBeforeItPops()
    {
        var opener = new FocusAddress("cards", 3);
        var map = FocusMap.Grid([], Cards(8));
        var menu = new FocusOverlay(new("menu", 3, Layout: FocusZoneLayout.Vertical)) { ReturnTo = opener };
        Assert.Equal(Move("menu", 2), Key(map with { Overlay = menu }, "menu", 1, FocusInput.Down));
        Assert.Equal(new FocusRoute(FocusRouteKind.CloseOverlay, opener),
            Key(map with { Overlay = menu }, "menu", 2, FocusInput.Back));
        Assert.Equal(FocusRouteKind.Pop, FocusRouter.Route(map, opener, FocusInput.Back).Kind);
    }
}
