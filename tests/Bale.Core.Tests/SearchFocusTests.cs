using Bale.Core.Browse;

namespace Bale.Core.Tests;

public sealed class SearchFocusTests
{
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
        memory.NoteOpened(SearchFocus.Results);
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
        memory.NoteOpened(SearchFocus.People);
        Assert.True(memory.ReturnsToPerson);
        Assert.Equal(2, memory.ResolvePerson(["p0", "p1", "p2"]));
        Assert.Null(memory.ResolvePerson(["p0", "p1"]));
        // The result stays remembered for Down from People.
        Assert.Equal(1, memory.ResolveResult(results.Cards));

        memory.NoteZone(SearchFocus.Filters);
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
        Assert.True(SearchFocus.FocusRetryAfterFailure(SearchFocus.Filters));
        Assert.True(SearchFocus.FocusRetryAfterFailure(SearchFocus.Retry));
        Assert.True(SearchFocus.FocusRetryAfterFailure(null));
        Assert.False(SearchFocus.FocusRetryAfterFailure(SearchFocus.Field));
    }
}
