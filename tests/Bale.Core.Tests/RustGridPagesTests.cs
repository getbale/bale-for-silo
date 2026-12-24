using System.Text.Json;
using Bale.Core.Browse;
using Bale.Core.Connection;
using Bale.Core.Layout;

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
    public void ItSupportsTheSavedListsCollectionsRowsAndLibraryBrowse()
    {
        using var client = Client();
        Assert.True(RustGridPages.Supports(Personal(client, "watchlist")));
        Assert.True(RustGridPages.Supports(new SectionBrowseSource("s", "Row")));
        Assert.True(RustGridPages.Supports(LibraryCatalogSource.Collection("lib", "movie",
            new LibraryCollection("c", "Collection", null, false), client.LibraryBrowse)));
        Assert.True(RustGridPages.Supports(new LibraryCatalogSource("Movies", new LibraryBrowseQuery("lib", "movie", new()),
            client.LibraryBrowse)));
    }

    [Fact]
    public void ErrorTextsMatchTheXamlPage()
    {
        using var client = Client();
        using var results = new CatalogGridResults();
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
    public async Task ShelvesSkipEmptySectionsAndLeaveTheUnnamedOneWithoutAName()
    {
        using var pages = new TestGridPages();
        using var page = await pages.CollectionsAsync(("Sagas", ["a", "b"]), ("Empty", []), (null, ["c"]));
        using var grid = page.Cards!.Grid(0, LayoutTokens.Xbox, null, 1);
        using var doc = JsonDocument.Parse(grid.Span.ToArray());
        // An item without a section is in the first.
        Assert.Equal([0, 0, 1], doc.RootElement.GetProperty("items").EnumerateArray()
            .Select(item => item.TryGetProperty("section", out var section) ? section.GetInt32() : 0));
        Assert.Equal(["Sagas", null], doc.RootElement.GetProperty("sections").EnumerateArray().Select(name => name.GetString()));
        Assert.Equal("c", page.Cards.Card(2)!.Collection!.Id);
    }

    [Fact]
    public void ACardMenusChangeIsDrawnAtOnceAndAgainWhenTheServerRefusesIt()
    {
        foreach (var page in new[] { "RustGridPage.xaml.cs", "RustSearchPage.xaml.cs", "RustPersonPage.xaml.cs" })
        {
            var source = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "xbox-src", page));
            foreach (var change in new[] { @"\.SetFlags\(flags\);\s+DrawAgain\(.*flags\.ContentId\);", @"\.RestoreFlags\(contentId\);\s+DrawAgain\(.*contentId\);" })
                Assert.Matches(change, source);
        }
    }

    [Fact]
    public async Task ACollectionsListCountsItsCollectionsWhileItHasAny()
    {
        using var client = Client();
        using var pages = new TestGridPages();
        using var results = new CatalogGridResults();
        var source = new LibraryCollectionsSource("7", "Library", "movie", client.LibraryBrowse);
        using var none = await pages.CollectionsAsync(("Empty", []));
        using var one = await pages.CollectionsAsync(("Sagas", ["a"]));
        using var many = await pages.CollectionsAsync(("Sagas", ["a", "b"]), (null, ["a"]));
        foreach (var (page, label) in new[] { (none, null), (one, "1 collection"), (many, "3 collections") })
        {
            Assert.True(results.Apply(results.Begin(), page));
            Assert.Equal(label, RustGridPages.Count(source, results));
        }
    }

    [Fact]
    public void LibraryBrowseEndsWithJumpToLetterAndNamesItsChosenEntry()
    {
        using var client = Client();
        var browse = new LibraryCatalogSource("Movies", new LibraryBrowseQuery("lib", "movie", new()), client.LibraryBrowse);
        var controls = RustGridPages.Controls(browse, false);
        Assert.Equal([RustGridControlKind.Sort, RustGridControlKind.Filter, RustGridControlKind.Jump],
            controls.Select(control => control.Kind));
        using var doc = JsonDocument.Parse(RustGridPages.HeaderJson(null, null, controls, RustGridPages.LetterOf(
            browse.Query.Filter.SelectPrefix("C"))));
        Assert.Equal(2, doc.RootElement.GetProperty("letters").GetProperty("jump").GetInt32());
        Assert.Equal(4, doc.RootElement.GetProperty("letters").GetProperty("chosen").GetInt32());
        Assert.Equal(1, RustGridPages.LetterOf(browse.Query.Filter.SelectPrefix(RustGridPages.Letters[1])));
        Assert.Equal(0, RustGridPages.LetterOf(browse.Query.Filter));
        Assert.Equal(28, RustGridPages.Letters.Count);
        Assert.Equal("Failed to load library", RustGridPages.ErrorText(browse, new CatalogGridResults()));
        // Without a known-empty library, an empty Browse reads as hidden by filters and offers Clear filters.
        Assert.Equal("Clear filters", RustGridPages.EmptyAction(browse, new CatalogGridResults()));
    }

    [Fact]
    public void PagesWithoutLettersWriteNoLetters()
    {
        using var doc = JsonDocument.Parse(RustGridPages.HeaderJson(null, null, [], 3));
        Assert.Equal(JsonValueKind.Null, doc.RootElement.GetProperty("letters").ValueKind);
    }
}
