using System.Text.Json;
using Bale.Core.Browse;
using Bale.Core.Connection;

namespace Bale.Core.Tests;

public class RustGridPagesTests
{
    private static SiloClient Client()
    {
        ServerAddress.TryParse("silo.example.com", out var server);
        return new SiloClient(server, new ClientIdentity("d", "Test Xbox", "xbox", "Bale"), new StubHandler());
    }

    private static LibraryCatalogSource Personal(SiloClient client, string list, string? mediaType = null) =>
        new("Saved", new LibraryBrowseQuery(null, mediaType, new(), PersonalList: list), client.LibraryBrowse);

    [Fact]
    public void ItSupportsTheSavedListsCollectionsAndRowsButNotLibraryBrowse()
    {
        using var client = Client();
        Assert.True(RustGridPages.Supports(Personal(client, "watchlist")));
        Assert.True(RustGridPages.Supports(new SectionBrowseSource("s", "Row")));
        Assert.True(RustGridPages.Supports(LibraryCatalogSource.Collection("lib", "movie",
            new LibraryCollection("c", "Collection", null, false), client.LibraryBrowse)));
        Assert.False(RustGridPages.Supports(new LibraryCatalogSource("Movies", new LibraryBrowseQuery("lib", "movie", new()),
            client.LibraryBrowse)));
    }

    [Fact]
    public void ErrorTextsMatchTheXamlPage()
    {
        using var client = Client();
        var results = new CatalogGridResults();
        Assert.Equal("Couldn't load your watchlist.", RustGridPages.ErrorText(Personal(client, "watchlist"), results));
        Assert.Equal("Couldn't load your favorites.", RustGridPages.ErrorText(Personal(client, "favorites"), results));
        Assert.Equal("Couldn't load this row.", RustGridPages.ErrorText(new SectionBrowseSource("s", "Row"), results));
    }

    [Fact]
    public void SavedListsShowSortAndFilterAndInlineFavoritesItsKinds()
    {
        using var client = Client();
        var controls = RustGridPages.Controls(Personal(client, "favorites", "movie"), inlineFavorites: true);
        Assert.Equal([RustGridControlKind.Movies, RustGridControlKind.TvShows, RustGridControlKind.Sort, RustGridControlKind.Filter],
            controls.Select(control => control.Kind));
        Assert.True(controls[0].Active);
        Assert.False(controls[1].Active);
        Assert.StartsWith("Sort · ", controls[2].Label);
        Assert.Equal("Filter", controls[3].Name);
        Assert.Empty(RustGridPages.Controls(new SectionBrowseSource("s", "Row"), false));
    }

    [Fact]
    public void ActiveFiltersAddABadgeAndClear()
    {
        using var client = Client();
        var source = Personal(client, "watchlist");
        source.SetFilter(source.Query.Filter.ApplyFacets(new LibraryFacetSelection().Toggle(LibraryFacet.Genre, "Drama")));
        var controls = RustGridPages.Controls(source, false);
        Assert.Equal("1", controls[1].Badge);
        Assert.True(controls[1].Active);
        Assert.Equal("Filter, 1 active", controls[1].Name);
        Assert.Equal(RustGridControlKind.Clear, controls[2].Kind);
        Assert.Equal(MediaGridEmptyState.NoMatches, RustGridPages.EmptyState(source, new CatalogGridResults()));
    }

    [Fact]
    public void TheHeaderJsonNamesGlyphsInLowerCase()
    {
        var json = RustGridPages.HeaderJson("3 items", null,
            [new RustGridControl(RustGridControlKind.Sort, "Sort · Title", "A–Z", RustGridGlyph.Sort, null, false, "Sort")]);
        using var doc = JsonDocument.Parse(json);
        Assert.Equal("3 items", doc.RootElement.GetProperty("count").GetString());
        Assert.Equal(JsonValueKind.Null, doc.RootElement.GetProperty("caption").ValueKind);
        var control = doc.RootElement.GetProperty("controls")[0];
        Assert.Equal("sort", control.GetProperty("glyph").GetString());
        Assert.Equal("A–Z", control.GetProperty("detail").GetString());
    }

    [Fact]
    public void SectionsAreWrittenWithEachItemsShelf()
    {
        var item = new RustGridItem("a", "A", "A", null, null, false, null, []) { Section = 1 };
        using var doc = JsonDocument.Parse(RustGridItems.Json([item], null, CardOverlayPreset.Band, ["Shelf", null]));
        Assert.Equal(1, doc.RootElement.GetProperty("items")[0].GetProperty("section").GetInt32());
        Assert.Equal(JsonValueKind.Null, doc.RootElement.GetProperty("sections")[1].ValueKind);
    }

    [Fact]
    public void ShelvesSkipEmptySectionsAndLeaveTheUnnamedOneWithoutAName()
    {
        LibraryCollection Collection(string id) => new(id, id, null, false);
        var (shelf, names, collections) = RustGridPages.Shelves([
            new LibraryCollectionSection("Sagas", [Collection("a"), Collection("b")]),
            new LibraryCollectionSection("Empty", []),
            new LibraryCollectionSection("", [Collection("c")]),
        ]);
        Assert.Equal([0, 0, 1], shelf);
        Assert.Equal(["Sagas", null], names);
        Assert.Equal("c", collections[2].Id);
    }
}
