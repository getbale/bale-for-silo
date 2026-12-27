using Bale.Core.Browse;
using Bale.Core.Tests.Reference;

namespace Bale.Core.Tests;

// A library's Collections list.
public sealed partial class GridFeedTests
{
    private static async Task<GridPageResult> SameCollectionsAsync(LoopbackApiServer server, SiloClient old, SiloClient client, string libraryId = "7", string? json = null)
    {
        var start = server.Requests.Length;
        var expected = await CollectionsPageReference.LoadAsync(LibraryLoaderReference.Of(old), libraryId);
        var middle = server.Requests.Length;
        var actual = await client.Grids.CollectionsAsync(libraryId);
        Assert.Equal(Asked(server.Requests[start..middle]), Asked(server.Requests[middle..]));
        Assert.True((expected.Cards.Count, true) == (actual.Total!.Value, actual.TotalExact), $"{expected.Cards.Count} is not {actual.Total}: {json}");
        Assert.True(actual is { Next: null, Unchanged: false });
        RustPortCatalogDifferentialTests.AssertSameShelves(expected, libraryId, actual.Cards!.Page);
        return actual;
    }

    [Theory]
    [InlineData("""
        {"groups":[
          {"name":"Later","sort_order":3,"kind":"user_collections","collections":[{"id":"2","title":"Mine","poster_url":"/p/2.jpg"},{"id":"1"}]},
          {"name":"Empty","sort_order":0,"collections":[]},
          {"name":"Earlier","sort_order":1,"collections":[{"id":"1","title":"One","poster_url":"/p/1.jpg"},{"id":"1","title":"Twice"}]}],
         "ungrouped":{"sort_order":2,"collections":[{"id":"3","title":"Loose"}]},"collections":[{"id":"9"}]}
        """, "Earlier", "", "Later")]
    [InlineData("""{"collections":[{"id":"1","title":"One"},{"id":"2","title":"Two"}]}""", "")]
    [InlineData("""{"groups":[],"collections":[{"id":"1"}]}""", "")]
    [InlineData("""{"groups":[],"ungrouped":{},"collections":[{"id":"1"}]}""")]
    [InlineData("""{"groups":[{"name":"Empty"}],"collections":[{"id":"1"}]}""")]
    [InlineData("""{"groups":[{"name":"B","collections":[{"id":"1"}]},{"name":"A","collections":[{"id":"2"}]}],"ungrouped":{"sort_order":0,"collections":[{"id":"3"}]}}""", "B", "A", "")]
    [InlineData("""{"collections":[]}""")]
    [InlineData("{}")]
    public async Task CollectionsKeepTheServersShelves(string json, params string[] names)
    {
        using var server = new LoopbackApiServer(_ => (200, json));
        using var old = SignedIn(server);
        using var client = SignedIn(server);
        var read = await SameCollectionsAsync(server, old, client, "a/7");
        using var cards = read.Cards!;
        Assert.Equal(names, cards.Rows.Select(row => row.Title));
        var again = await client.Grids.CollectionsAsync("a/7", read.Digest);
        Assert.True(again is { Unchanged: true, Cards: null });
        Assert.False((await client.Grids.CollectionsAsync("8", read.Digest)).Unchanged);
    }

    [Fact]
    public async Task CardsAreFoundByTheirTitleThroughAllShelves()
    {
        using var server = new LoopbackApiServer(_ => (200, """
            {"groups":[{"name":"One","sort_order":0,"collections":[{"id":"a"},{"id":"b"}]},{"sort_order":1,"collections":[{"id":"b"},{"id":"c"}]}]}
            """));
        using var client = SignedIn(server);
        using var cards = (await client.Grids.CollectionsAsync("7")).Cards!;
        Assert.Equal((1, 3, null), (cards.Page.Index("b"), cards.Page.Index("c"), cards.Page.Index("x")));
        Assert.Equal(4, cards.Page.Names(0).Length);
        Assert.Empty(cards.Page.Names(4));
    }

    [Fact]
    public async Task RandomCollectionsAreTheSame()
    {
        var answers = new CatalogAnswerGenerator(new Random(42000));
        var json = "";
        using var server = new LoopbackApiServer(_ => (200, json));
        using var old = SignedIn(server);
        using var client = SignedIn(server);
        for (var i = 0; i < 150; i++)
        {
            json = answers.CollectionShelves();
            (await SameCollectionsAsync(server, old, client, json: json)).Cards!.Dispose();
        }
    }

    [Fact]
    public async Task RefusedCollectionsKeepTheServersWordsAndAStopEndsThem()
    {
        using var server = new LoopbackApiServer(_ => (403, """{"title":"Forbidden","detail":"Not for this profile"}"""));
        using var old = SignedIn(server);
        using var client = SignedIn(server);
        var expected = await Assert.ThrowsAnyAsync<ApiException>(() => LibraryLoaderReference.Of(old).CollectionsAsync("7"));
        AssertSameError(expected, await Assert.ThrowsAnyAsync<ApiException>(() => client.Grids.CollectionsAsync("7")));
        using var cancelled = new CancellationTokenSource();
        cancelled.Cancel();
        var asked = server.Requests.Length;
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => client.Grids.CollectionsAsync("7", cancellationToken: cancelled.Token));
        Assert.Equal(asked, server.Requests.Length);
    }
}
