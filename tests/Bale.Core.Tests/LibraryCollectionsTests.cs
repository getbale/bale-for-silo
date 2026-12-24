using Bale.Core.Browse;
using Bale.Core.Native;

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
    public async Task CatalogSourceReadsAllShelvesInServerOrderAndRetainsTheirCards()
    {
        using var silo = new TestSilo("""
            {
              "groups": [
                {"name":"Later","sort_order":3,"kind":"user_collections","collections":[{"id":"2","title":"User"}]},
                {"name":"Earlier","sort_order":1,"collections":[{"id":"1","title":"Library"}]}
              ],
              "ungrouped":{"sort_order":2,"collections":[{"id":"3","title":"Ungrouped"}]}
            }
            """);
        var source = new LibraryCollectionsSource("7", "Library", "movie", silo.Client.LibraryBrowse);
        using var results = new CatalogGridResults();
        var request = results.Begin();
        using var page = await source.LoadPageAsync(silo.Client.Grids, ArtworkWidths.Tv1080, request);

        Assert.Equal("/api/v2/library/7/collections", Assert.Single(silo.Requests).Path);
        Assert.True(results.Apply(request, page));
        Assert.False(results.HasMore);
        Assert.Equal(["1", "3", "2"], results.Cards.Ids());
        Assert.Equal([("Earlier", 1), ("", 1), ("Later", 1)], results.Cards!.Rows.Select(row => (row.Title, row.Cards)));
        Assert.Equal([false, false, true], Enumerable.Range(0, 3).Select(card => results.Cards.Card(card)!.Collection!.UserCollection));
        results.Begin();
        Assert.Null(results.Cards);
    }

    [Theory]
    [InlineData(false, null)]
    [InlineData(true, "movie")]
    [InlineData(false, "series")]
    [InlineData(true, "audiobook")]
    public async Task DetailDefaultsToCollectionOrderAndUsesTheCorrectSourceAndScope(bool user, string? mediaScope)
    {
        using var silo = new TestSilo("""{"items":[{"content_id":"1","title":"One","type":"movie"}],"page":{"has_more":false}}""", """{"genres":["Drama"]}""");
        var source = LibraryCatalogSource.Collection("7", mediaScope, Collection("12", user), silo.Client.LibraryBrowse);
        using var page = await source.LoadAsync(silo);
        await source.FiltersAsync(silo.Client.Grids);
        var query = silo.Requests[0].Query;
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
        Assert.Equal("7", source.OpensIn);
        Assert.Null(LibraryCatalogSource.Collection("", null, Collection("12", user), silo.Client.LibraryBrowse).OpensIn);
        Assert.True(source.IsCollection);
        Assert.Equal(LibrarySortOption.CollectionOrder, source.Query.Filter.Sort);
        var selected = source.Query.Filter.SelectSort(LibrarySortOption.CollectionOrder);
        Assert.Same(source.Query.Filter, selected);
        source.SetFilter(selected.SelectSort(LibrarySortOption.Title));
        Assert.False(source.ShowsAlphabet);
        var facets = silo.Requests[1].Query;
        Assert.Equal(user ? "user_collection" : "library_collection", facets["source"]);
        Assert.Equal("12", facets["collection_id"]);
        Assert.False(facets.ContainsKey("library_id"));
        Assert.Equal(LibrarySortOption.CollectionOrder, LibrarySortOption.For(mediaScope, collection: true)[0]);
    }

    /// <summary>TvAppNavigation.kt onOpenCollection: its titles can live in other libraries, so its own one only names the choices.</summary>
    [Theory]
    [InlineData(false, "3", "shows", "series")]
    [InlineData(false, "3", null, null)]
    [InlineData(true, null, null, null)]
    public void ACollectionOnATitlesPageOpensUnscoped(bool user, string? library, string? libraryType, string? controls)
    {
        using var silo = new TestSilo();
        var card = new PageCard("collection", "", "Heists", null, null, new("https://silo.example.com/p/12.jpg"), null, null, null, null, null,
            null, null, null, null, false, false, false, null, null, null, null, new("12", user, library, null));
        var source = LibraryCatalogSource.FromTitlePage(card, libraryType, silo.Client.LibraryBrowse);
        Assert.Equal("Heists", source.Title);
        Assert.Equal(new LibraryBrowseQuery(null, null, source.Query.Filter, "12", user), source.Query);
        Assert.Equal(LibrarySortOption.CollectionOrder, source.SortOptions[0]);
        Assert.Equal(controls, source.ControlsMediaType);
        Assert.Throws<ArgumentException>(() => LibraryCatalogSource.FromTitlePage(card with { Collection = null }, null, silo.Client.LibraryBrowse));
    }

    [Theory]
    [InlineData("movies", "movie")]
    [InlineData("Film", "movie")]
    [InlineData("shows", "series")]
    [InlineData("tv", "series")]
    [InlineData("audiobooks", "audiobook")]
    [InlineData("mixed", null)]
    [InlineData("music", null)]
    [InlineData(null, null)]
    public void ALibrarysTypePicksTheControlsOfItsCollections(string? libraryType, string? controls) =>
        Assert.Equal(controls, LibraryCatalogSource.ControlsForLibrary(libraryType));

    [Fact]
    public void ACollectionsTabScopeStillWinsOverTheControlsType()
    {
        using var silo = new TestSilo();
        var scoped = LibraryCatalogSource.Collection("7", "movie", Collection("c1"), silo.Client.LibraryBrowse, "series");
        Assert.Equal("movie", scoped.ControlsMediaType);
        Assert.Equal(new LibraryBrowseQuery("7", "movie", scoped.Query.Filter, "c1", false), scoped.Query);
        Assert.Null(LibraryCatalogSource.Collection("7", null, Collection("c1"), silo.Client.LibraryBrowse).ControlsMediaType);
    }

    [Fact]
    public async Task CollectionMembersKeepSquareAudiobooksAndDrainEbookOnlyPages()
    {
        using var silo = new TestSilo("""{"items":[{"content_id":"hidden","type":"ebook"}],"page":{"has_more":true,"next_cursor":"audio"}}""",
            """{"items":[{"content_id":"audio","type":"audiobook","title":"A book"}],"page":{"has_more":false}}""");
        var source = LibraryCatalogSource.Collection("7", null, Collection("12", true), silo.Client.LibraryBrowse);
        using var page = await source.LoadAsync(silo);
        Assert.Equal("audio", Assert.Single(page.Cards.Ids()));
        // The grid draws a square cover for this type.
        Assert.Equal("audiobook", page.Cards!.Card(0)!.Type);
        Assert.Equal("audio", silo.Requests[1].Query["cursor"]);
        Assert.Null(page.Next);
    }
}
