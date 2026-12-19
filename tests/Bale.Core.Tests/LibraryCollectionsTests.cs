using System.Globalization;
using Bale.Core.Browse;
using Bale.Core.Connection;
using Bale.Core.Layout;

namespace Bale.Core.Tests;

public class LibraryCollectionsTests
{
    private static LibraryCollection Collection(string id, bool user = false) => new(id, "Collection " + id, null, user);

    [Theory]
    [InlineData(LibraryTabType.Movies)]
    [InlineData(LibraryTabType.Series)]
    [InlineData(LibraryTabType.Audiobooks)]
    public void CollectionsPillFollowsTheOfficialSetOrderAndRemainsUntilProbed(LibraryTabType type)
    {
        Assert.Equal([LibrarySection.Recommended, LibrarySection.Browse, LibrarySection.Collections], LibrarySections.For(type, null));
        Assert.Equal(LibrarySections.For(type, null), LibrarySections.For(type, true));
        Assert.Equal([LibrarySection.Recommended, LibrarySection.Browse], LibrarySections.For(type, false));
        Assert.DoesNotContain(LibrarySection.Collections, LibrarySections.For(LibraryTabType.Music, true));
    }

    [Fact]
    public void EveryNonEmptySectionStartsOnItsOwnRowIncludingTheUnnamedSection()
    {
        var grid = new LibraryCollectionsGrid([
            new("Empty", []),
            new("First", [Collection("1"), Collection("2")]),
            new("", [Collection("3")]),
            new("Last", [Collection("4")]),
        ], columns: 6);

        Assert.Equal([0, 1, 6, 12], grid.Cells.Select(cell => cell.Slot));
        Assert.Equal([0, 2, 3], grid.FocusRowStarts);
        Assert.Equal([1, 1, 2, 3], grid.Cells.Select(cell => cell.SectionIndex));
        Assert.Equal(["First", "First", null, "Last"], grid.Cells.Select(cell => cell.ShelfName));
        Assert.Equal(["1", "2", "3", "4"], grid.Cells.Select(cell => cell.Collection.Id));
        Assert.Equal(13, grid.SlotCount);

        var empty = new LibraryCollectionsGrid([new("Empty", [])], columns: 6);
        Assert.Empty(empty.Cells);
        Assert.Empty(empty.FocusRowStarts);
        Assert.Equal(0, empty.SlotCount);
        Assert.Throws<ArgumentOutOfRangeException>(() => new LibraryCollectionsGrid([], 0));
    }

    [Fact]
    public void EightColumnGridKeepsFullRowsAndAddsPaddingOnlyBetweenSections()
    {
        var columns = LayoutTokens.Xbox.Poster.Count;
        Assert.Equal(8, columns);
        var first = Enumerable.Range(0, 10).Select(i => Collection(i.ToString())).ToList();
        var second = Enumerable.Range(10, 9).Select(i => Collection(i.ToString())).ToList();

        var grouped = new LibraryCollectionsGrid([new("First", first), new("Second", second)], columns);
        Assert.Equal([0, 8, 10, 18], grouped.FocusRowStarts);
        Assert.Equal(Enumerable.Range(0, 10).Concat(Enumerable.Range(16, 9)), grouped.Cells.Select(cell => cell.Slot));
        Assert.Equal(25, grouped.SlotCount);

        var ungrouped = new LibraryCollectionsGrid([new("", first)], columns);
        Assert.Equal([0, 8], ungrouped.FocusRowStarts);
        Assert.Equal(Enumerable.Range(0, 10), ungrouped.Cells.Select(cell => cell.Slot));
        Assert.All(ungrouped.Cells, cell => Assert.Null(cell.ShelfName));
        Assert.Equal(10, ungrouped.SlotCount);
    }

    [Fact]
    public void HeaderCountFormatsTotalCollectionsAcrossAllGroups()
    {
        var enUs = CultureInfo.GetCultureInfo("en-US");
        Assert.Null(LibraryCollectionsGrid.CountLabel(0, enUs));
        Assert.Equal("1 collection", LibraryCollectionsGrid.CountLabel(1, enUs));
        Assert.Equal("84 collections", LibraryCollectionsGrid.CountLabel(84, enUs));
        Assert.Equal("1,234 collections", LibraryCollectionsGrid.CountLabel(1234, enUs));

        var empty = new LibraryCollectionsGrid([new("Empty", [])], LayoutTokens.Xbox.Poster.Count);
        Assert.Null(empty.CountText);

        var grouped = new LibraryCollectionsGrid([
            new("Library", [Collection("1"), Collection("2")]),
            new("Personal", [Collection("3")]),
        ], LayoutTokens.Xbox.Poster.Count);
        Assert.Equal("3 collections", grouped.CountText);
    }

    [Fact]
    public void ShelfSlotsRestOnTheSharedGridLinesEvenWithVeryShortSections()
    {
        var tokens = LayoutTokens.Xbox;
        var columns = tokens.Poster.Count;
        var pitch = tokens.GridRowPitch;
        var grid = new LibraryCollectionsGrid([
            new("First", [Collection("1")]),
            new("Second", [Collection("2")]),
            new("", [Collection("3")]),
            new("Last", [Collection("4")]),
        ], columns);

        double Rest(int card, double destination) =>
            Reference.CatalogGridLayoutReference.RestingOffset(grid.Cells[card].Slot, grid.SlotCount, columns, pitch, 0, 0, destination);

        Assert.Equal(0, Rest(0, 0));
        Assert.Equal(0, Rest(1, 0));
        Assert.Equal(pitch, Rest(2, 0));
        Assert.Equal(2 * pitch, Rest(3, pitch));
        Assert.Equal(2 * pitch, Rest(2, 2 * pitch));
        Assert.Equal(pitch, Rest(1, 2 * pitch));
        Assert.Equal(0, Rest(0, pitch));
    }

    [Fact]
    public async Task CatalogSourceReadsAllShelvesInServerOrderAndRetainsTheirCards()
    {
        ServerAddress.TryParse("silo.example.com", out var server);
        var stub = new StubHandler().Enqueue("""
            {
              "groups": [
                {"name":"Later","sort_order":3,"kind":"user_collections","collections":[{"id":"2","title":"User"}]},
                {"name":"Earlier","sort_order":1,"collections":[{"id":"1","title":"Library"}]}
              ],
              "ungrouped":{"sort_order":2,"collections":[{"id":"3","title":"Ungrouped"}]}
            }
            """);
        using var client = new SiloClient(server, new ClientIdentity("d", "Test Xbox", "xbox", "Bale"), stub);
        var source = new LibraryCollectionsSource("7", "Library", "movie", client.LibraryBrowse);
        var results = new CatalogGridResults();
        var request = results.Begin();
        var page = await source.LoadPageAsync(client.Browse, ArtworkWidths.Tv1080, request.Continuation);

        Assert.Equal("/api/v2/library/7/collections", Assert.Single(stub.Requests).RequestUri!.AbsolutePath);
        Assert.True(results.Apply(request, page));
        Assert.False(results.HasMore);
        Assert.Equal(["1", "3", "2"], results.Items.Select(card => card.ContentId));
        Assert.All(results.Items, card => Assert.Empty(card.OverlayValues));
        var layout = new LibraryCollectionsGrid(results.CollectionSections!, LayoutTokens.Xbox.Poster.Count);
        Assert.Equal(["Earlier", null, "Later"], layout.Cells.Select(cell => cell.ShelfName));
        Assert.True(source.OpenCollection(layout.Cells[2].Collection).Query.UserCollection);
        results.Begin();
        Assert.Null(results.CollectionSections);
    }

    [Theory]
    [InlineData(false, null)]
    [InlineData(true, "movie")]
    [InlineData(false, "series")]
    [InlineData(true, "audiobook")]
    public async Task DetailDefaultsToCollectionOrderAndUsesTheCorrectSourceAndScope(bool user, string? mediaScope)
    {
        ServerAddress.TryParse("silo.example.com", out var server);
        var stub = new StubHandler().Enqueue("""{"items":[{"content_id":"1","title":"One","type":"movie"}],"page":{"has_more":false}}""")
            .Enqueue("""{"genres":["Drama"]}""");
        using var client = new SiloClient(server, new ClientIdentity("d", "Test Xbox", "xbox", "Bale"), stub);
        var source = LibraryCatalogSource.Collection("7", mediaScope, Collection("12", user), client.LibraryBrowse);
        await source.LoadPageAsync(client.Browse, ArtworkWidths.Tv1080, null);
        await source.FiltersAsync();
        var query = Query(stub.Requests[0]);
        Assert.Equal(user ? "user_collection" : "library_collection", query["source"]);
        Assert.Equal("12", query["collection_id"]);
        Assert.Equal("60", query["limit"]);
        Assert.False(query.ContainsKey("sort"));
        var scoped = mediaScope is "movie" or "series";
        Assert.Equal(scoped, query.ContainsKey("library_id"));
        Assert.Equal(scoped, query.ContainsKey("type"));
        if (scoped)
        {
            Assert.Equal(mediaScope, query["type"]);
            Assert.Equal("7", query["library_id"]);
        }
        Assert.Equal(mediaScope, source.ControlsMediaType);
        Assert.True(source.IsCollection);
        Assert.Equal(LibrarySortOption.CollectionOrder, source.Query.Filter.Sort);
        var selected = source.Query.Filter.SelectSort(LibrarySortOption.CollectionOrder);
        Assert.Same(source.Query.Filter, selected);
        source.SetFilter(selected.SelectSort(LibrarySortOption.Title));
        Assert.False(source.ShowsAlphabet);
        var facets = Query(stub.Requests[1]);
        Assert.Equal(user ? "user_collection" : "library_collection", facets["source"]);
        Assert.Equal("12", facets["collection_id"]);
        Assert.False(facets.ContainsKey("library_id"));
        Assert.Equal(LibrarySortOption.CollectionOrder, LibrarySortOption.For(mediaScope, collection: true)[0]);
    }

    [Fact]
    public async Task CollectionMembersKeepSquareAudiobooksAndDrainEbookOnlyPages()
    {
        ServerAddress.TryParse("silo.example.com", out var server);
        var stub = new StubHandler().Enqueue("""{"items":[{"content_id":"hidden","type":"ebook"}],"page":{"has_more":true,"next_cursor":"audio"}}""")
            .Enqueue("""{"items":[{"content_id":"audio","type":"audiobook","title":"A book"}],"page":{"has_more":false}}""");
        using var client = new SiloClient(server, new ClientIdentity("d", "Test Xbox", "xbox", "Bale"), stub);
        var source = LibraryCatalogSource.Collection("7", null, Collection("12", true), client.LibraryBrowse);
        var page = await source.LoadPageAsync(client.Browse, ArtworkWidths.Tv1080, null);
        Assert.Equal("audio", Assert.Single(page.Cards).ContentId);
        Assert.Equal(1, page.Cards[0].PosterAspectRatio);
        Assert.Equal("audio", Query(stub.Requests[1])["cursor"]);
        Assert.False(page.HasMore);
    }

    private static Dictionary<string, string> Query(HttpRequestMessage request) => request.RequestUri!.Query.TrimStart('?')
        .Split('&').Select(pair => pair.Split('=', 2)).ToDictionary(pair => Uri.UnescapeDataString(pair[0]), pair => Uri.UnescapeDataString(pair[1]));
}
