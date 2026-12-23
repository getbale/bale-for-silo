using Bale.Core.Browse;

namespace Bale.Core.Tests;

public sealed class SearchFocusMapTests
{
    private static readonly FocusZone TopBar = new("bar", 5) { Selected = 0 };

    private static FocusMap Map(int fieldCount = 2, int people = 4, int? person = null, int results = 14,
        int? remembered = null, int retry = 0, int? below = null) =>
        FocusMap.Search(TopBar,
            new("field", fieldCount),
            new("filters", 3) { Selected = 1 },
            new("people", people) { Remembered = person },
            new("results", results, Columns: 6) { Remembered = remembered },
            retry > 0 ? new FocusZone("retry", retry) : null,
            below);

    private static FocusRoute Key(FocusMap map, string zone, int item, FocusInput input) =>
        FocusRouter.Route(map, new(zone, item), input);

    private static FocusRoute Move(string zone, int item) => new(FocusRouteKind.Move, new(zone, item));

    // PM-Search-1: entry and the downward order field → filters → people → results.
    [Fact]
    public void OpensOnTheFieldAndStepsDownThroughTheZones()
    {
        var map = Map(person: 2, remembered: 9);
        Assert.Equal(Move(FocusMap.SearchField, 0), FocusRouter.Route(map, null, FocusInput.Open));
        Assert.Equal(Move(FocusMap.SearchFilters, 1), Key(map, FocusMap.SearchField, 0, FocusInput.Down));
        Assert.Equal(Move(FocusMap.SearchFilters, 1), Key(map, FocusMap.SearchField, 1, FocusInput.Down));
        Assert.Equal(Move(FocusMap.SearchPeople, 2), Key(map, FocusMap.SearchFilters, 0, FocusInput.Down));
        Assert.Equal(Move(FocusMap.SearchResults, 9), Key(map, FocusMap.SearchPeople, 2, FocusInput.Down));
        Assert.Equal(Move(FocusMap.SearchField, 0), Key(map, FocusMap.SearchFilters, 2, FocusInput.Up));
        Assert.Equal(Move(FocusMap.TopBar, 0), Key(map, FocusMap.SearchField, 0, FocusInput.Up));
        Assert.Equal(Move(FocusMap.SearchField, 0), Key(map, FocusMap.TopBar, 0, FocusInput.Down));
    }

    // PM-Search-1: the field row is the query box then Clear; nothing sideways beyond it.
    [Fact]
    public void FieldRowHoldsClearAndStops()
    {
        var map = Map();
        Assert.Equal(Move(FocusMap.SearchField, 1), Key(map, FocusMap.SearchField, 0, FocusInput.Right));
        Assert.Equal(Move(FocusMap.SearchField, 0), Key(map, FocusMap.SearchField, 1, FocusInput.Left));
        Assert.Equal(FocusRouteKind.Stop, Key(map, FocusMap.SearchField, 1, FocusInput.Right).Kind);
        Assert.Equal(FocusRouteKind.Stop, Key(map, FocusMap.SearchField, 0, FocusInput.Left).Kind);
        Assert.Equal(FocusRouteKind.Stop, Key(Map(fieldCount: 1), FocusMap.SearchField, 0, FocusInput.Right).Kind);
    }

    // PM-Search-1: Up from the first result row → the remembered person, else the selected filter; nothing sideways.
    [Fact]
    public void UpFromTheFirstRowReachesPeopleElseTheSelectedFilter()
    {
        Assert.Equal(Move(FocusMap.SearchPeople, 3), Key(Map(person: 3), FocusMap.SearchResults, 4, FocusInput.Up));
        Assert.Equal(Move(FocusMap.SearchPeople, 0), Key(Map(), FocusMap.SearchResults, 4, FocusInput.Up));
        Assert.Equal(Move(FocusMap.SearchFilters, 1), Key(Map(people: 0), FocusMap.SearchResults, 0, FocusInput.Up));
        Assert.Equal(Move(FocusMap.SearchResults, 2), Key(Map(), FocusMap.SearchResults, 8, FocusInput.Up));
        Assert.Equal(FocusRouteKind.Stop, Key(Map(), FocusMap.SearchResults, 5, FocusInput.Right).Kind);
        Assert.Equal(FocusRouteKind.Stop, Key(Map(), FocusMap.SearchPeople, 3, FocusInput.Right).Kind);
        Assert.Equal(Move(FocusMap.SearchFilters, 1), Key(Map(), FocusMap.SearchPeople, 0, FocusInput.Up));
    }

    // Down from a portrait lands on the first-row card beneath it, never a sideways fallback.
    [Fact]
    public void DownFromPeopleTakesTheCardBeneath()
    {
        Assert.Equal(Move(FocusMap.SearchResults, 3), Key(Map(below: 3, remembered: 9), FocusMap.SearchPeople, 1, FocusInput.Down));
        Assert.Equal(Move(FocusMap.SearchResults, 13), Key(Map(below: 40), FocusMap.SearchPeople, 1, FocusInput.Down));
    }

    // ST-2 and PM-Grid-2: a shown Retry sits below the results; the last row reaches it, Up returns.
    [Fact]
    public void RetryFollowsTheContent()
    {
        var failed = Map(people: 0, results: 0, retry: 1);
        Assert.Equal(Move(FocusMap.SearchRetry, 0), Key(failed, FocusMap.SearchFilters, 1, FocusInput.Down));
        Assert.Equal(Move(FocusMap.SearchFilters, 1), Key(failed, FocusMap.SearchRetry, 0, FocusInput.Up));
        Assert.Equal(FocusRouteKind.Stop, Key(failed, FocusMap.SearchRetry, 0, FocusInput.Down).Kind);

        var withPeople = Map(person: 2, results: 0, retry: 1);
        Assert.Equal(Move(FocusMap.SearchPeople, 2), Key(withPeople, FocusMap.SearchRetry, 0, FocusInput.Up));
        Assert.Equal(Move(FocusMap.SearchRetry, 0), Key(withPeople, FocusMap.SearchPeople, 2, FocusInput.Down));

        var paging = Map(results: 14, retry: 1);
        Assert.Equal(Move(FocusMap.SearchRetry, 0), Key(paging, FocusMap.SearchResults, 13, FocusInput.Down));
        Assert.Equal(FocusRouteKind.Stop, Key(Map(), FocusMap.SearchResults, 13, FocusInput.Down).Kind);
    }

    // Empty results: nothing below the filters takes focus, so the field keeps it (PM-Search-1).
    [Fact]
    public void EmptyResultsLeaveNothingBelowTheFilters()
    {
        var empty = Map(people: 0, results: 0);
        Assert.Equal(FocusRouteKind.Stop, Key(empty, FocusMap.SearchFilters, 1, FocusInput.Down).Kind);
        Assert.Equal(Move(FocusMap.SearchField, 0), FocusRouter.Route(empty, null, FocusInput.Open));
    }

    // BK-4: Back from the results (or any zone below the field) → the field; the next Back leaves Search.
    [Fact]
    public void BackReturnsToTheFieldThenLeaves()
    {
        var map = Map();
        Assert.Equal(Move(FocusMap.SearchField, 0), Key(map, FocusMap.SearchResults, 7, FocusInput.Back));
        Assert.Equal(Move(FocusMap.SearchField, 0), Key(map, FocusMap.SearchPeople, 1, FocusInput.Back));
        Assert.Equal(Move(FocusMap.SearchField, 0), Key(map, FocusMap.SearchFilters, 1, FocusInput.Back));
        Assert.Equal(Move(FocusMap.SearchField, 0), Key(Map(retry: 1, results: 0), FocusMap.SearchRetry, 0, FocusInput.Back));
        Assert.Equal(FocusRouteKind.Home, Key(map, FocusMap.SearchField, 0, FocusInput.Back).Kind);
        Assert.Equal(FocusRouteKind.Home, Key(map, FocusMap.SearchField, 1, FocusInput.Back).Kind);
        // BK-1.2: Back in the top bar returns to the page content first.
        Assert.Equal(Move(FocusMap.SearchField, 0), Key(map, FocusMap.TopBar, 0, FocusInput.Back));
    }

    // BK-1.1 / OV-3: an open card menu closes first.
    [Fact]
    public void BackClosesTheCardMenuFirst()
    {
        var map = Map() with
        {
            Overlay = new FocusOverlay(new("card-menu", 3)) { ReturnTo = new(FocusMap.SearchResults, 5) },
        };
        var route = Key(map, "card-menu", 1, FocusInput.Back);
        Assert.Equal(FocusRouteKind.CloseOverlay, route.Kind);
        Assert.Equal(new FocusAddress(FocusMap.SearchResults, 5), route.Target);
    }

    // RT-2…RT-4: returns resolve by content id, including after the results reload in a new order.
    [Fact]
    public async Task ReturnFindsTheResultById()
    {
        using var pages = new TestGridPages();
        using var shown = await pages.PageAsync(["a", "b", "c"]);
        using var moved = await pages.PageAsync(["x", "y", "a", "b"]);
        using var gone = await pages.PageAsync(["a", "c", "d"]);
        using var fewer = await pages.PageAsync(["z"]);
        using var none = await pages.PageAsync([]);
        var memory = new SearchFocus();
        memory.RememberResult("b", 1);
        memory.NoteOpened(FocusMap.SearchResults);
        Assert.False(memory.ReturnsToPerson);
        Assert.True(memory.ReturnsToResult);
        // A portrait taking focus while the page leaves does not change the return target.
        memory.RememberPerson("p0", 0);
        Assert.True(memory.ReturnsToResult);
        Assert.Equal(1, memory.ResolveResult(shown.Cards));
        Assert.Equal(3, memory.ResolveResult(moved.Cards));
        // Gone: its neighbour at the old index.
        Assert.Equal(1, memory.ResolveResult(gone.Cards));
        Assert.Equal(0, memory.ResolveResult(fewer.Cards));
        Assert.Null(memory.ResolveResult(none.Cards));
        Assert.Null(memory.ResolveResult(null));

        var map = Map(remembered: memory.ResolveResult(moved.Cards)) with
        {
            RememberedContent = new(FocusMap.SearchResults, 3),
        };
        Assert.Equal(Move(FocusMap.SearchResults, 3), FocusRouter.Route(map, null, FocusInput.Restore));
    }

    // RT-5: from a person page → that person, by id; a person is never swapped for a neighbour.
    [Fact]
    public async Task ReturnFindsThePersonById()
    {
        using var pages = new TestGridPages();
        using var results = await pages.PageAsync(["a", "b"]);
        var memory = new SearchFocus();
        memory.RememberResult("b", 1);
        memory.RememberPerson("p2", 1);
        memory.NoteOpened(FocusMap.SearchPeople);
        Assert.True(memory.ReturnsToPerson);
        Assert.Equal(2, memory.ResolvePerson(["p0", "p1", "p2"]));
        Assert.Null(memory.ResolvePerson(["p0", "p1"]));
        // The result stays remembered for Down from People.
        Assert.Equal(1, memory.ResolveResult(results.Cards));

        memory.NoteZone(FocusMap.SearchFilters);
        Assert.True(memory.ReturnsToPerson);
        Assert.Equal(2, memory.ResolvePerson(["p0", "p1", "p2"]));

        memory.Reset();
        Assert.False(memory.ReturnsToPerson);
        Assert.Null(memory.ResolveResult(results.Cards));
        Assert.Null(memory.ResolvePerson(["p2"]));
    }

    // ST-2: a failed search focuses Retry unless the viewer is typing in the field.
    [Fact]
    public void FailureFocusesRetryOutsideTheField()
    {
        Assert.True(SearchFocus.FocusRetryAfterFailure(FocusMap.SearchFilters));
        Assert.True(SearchFocus.FocusRetryAfterFailure(FocusMap.SearchRetry));
        Assert.True(SearchFocus.FocusRetryAfterFailure(null));
        Assert.False(SearchFocus.FocusRetryAfterFailure(FocusMap.SearchField));
    }

    // Other maps keep their Back.
    [Fact]
    public void OtherMapsHaveNoBackZone()
    {
        var grid = FocusMap.Grid([new FocusZone("toolbar", 2)], new FocusZone("cards", 4, Columns: 2));
        Assert.Null(grid.BackZone);
        Assert.Equal(FocusRouteKind.Pop, Key(grid, "cards", 3, FocusInput.Back).Kind);
    }
}
