using System.Net;
using System.Text.Json;
using Bale.Core.Browse;
using Microsoft.Kiota.Abstractions;

namespace Bale.Core.Tests;

public class LibraryBrowseTests
{
    private static LibraryBrowseQuery Library(LibraryBrowseFilter? filter = null) => new("7", "movie", filter ?? new());

    private static Task<GridPageResult> LoadAsync(TestSilo silo, LibraryBrowseQuery query, GridPageResult? before = null, ArtworkWidths? widths = null) =>
        silo.Client.Grids.BrowseAsync(query, widths ?? ArtworkWidths.Tv1080, before?.Next);

    private const string LastPage = """{"items":[{"content_id":"m2","title":"Two","type":"movie"}],"page":{"has_more":false}}""";
    private const string MorePage = """{"items":[{"content_id":"m1","title":"One","type":"movie"}],"page":{"has_more":true,"next_cursor":"opaque +/=?&"}}""";

    [Fact]
    public async Task DefaultIsScopedNewestFirstWithHundredItemCursorPages()
    {
        using var silo = new TestSilo(MorePage, LastPage);
        using var first = await LoadAsync(silo, Library());
        using var second = await LoadAsync(silo, Library(), first);

        Assert.Equal("m1", Assert.Single(first.Cards.Ids()));
        Assert.NotNull(first.Next);
        Assert.Equal("m2", Assert.Single(second.Cards.Ids()));
        Assert.Null(second.Next);
        var query = silo.Requests[0].Query;
        Assert.Equal("query", query["source"]);
        Assert.Equal("7", query["library_id"]);
        Assert.Equal("movie", query["type"]);
        Assert.Equal("100", query["limit"]);
        Assert.Equal("-added_at", query["sort"]);
        Assert.Equal("208", query["poster_width"]);
        Assert.False(query.ContainsKey("cursor"));
        Assert.False(query.ContainsKey("seek"));
        Assert.False(query.ContainsKey("offset"));
        Assert.Equal("opaque +/=?&", silo.Requests[1].Query["cursor"]);
    }

    [Fact]
    public async Task FacetsUsePostWithTypedGroupsAndArtworkInUrl()
    {
        var facets = new LibraryFacetSelection { MatchAll = false }.Toggle(LibraryFacet.Genre, "Sci-Fi & Fantasy")
            .Toggle(LibraryFacet.Decade, "2010").Toggle(LibraryFacet.WatchStatus, "unwatched")
            .Toggle(LibraryFacet.DynamicRange, "hdr");
        var filter = new LibraryBrowseFilter { Sort = LibrarySortOption.Title, Descending = false, Facets = facets, NamePrefix = "T" };
        using var silo = new TestSilo(MorePage, LastPage);
        using var page = await LoadAsync(silo, Library(filter));
        using var after = await LoadAsync(silo, Library(filter), page);

        Assert.Equal("POST", silo.Requests[0].Method);
        Assert.EndsWith("/catalog/query", silo.Requests[0].Path);
        Assert.Equal("208", silo.Requests[0].Query["poster_width"]);
        using var document = JsonDocument.Parse(silo.Requests[0].Body);
        var body = document.RootElement;
        Assert.Equal("query", body.GetProperty("source").GetString());
        Assert.Equal("7", body.GetProperty("library_id").GetString());
        Assert.Equal("movie", body.GetProperty("type").GetString());
        Assert.Equal("title", body.GetProperty("sort").GetString());
        Assert.Equal("asc", body.GetProperty("order").GetString());
        Assert.Equal("any", body.GetProperty("match").GetString());
        Assert.Equal("T", body.GetProperty("name_prefix").GetString());
        var groups = body.GetProperty("groups").EnumerateArray().ToList();
        Assert.Equal(4, groups.Count);
        var rules = groups.SelectMany(group => group.GetProperty("rules").EnumerateArray()).ToList();
        Assert.Equal("contains", rules.Single(rule => rule.GetProperty("field").GetString() == "genre").GetProperty("op").GetString());
        var years = rules.Single(rule => rule.GetProperty("field").GetString() == "year").GetProperty("value");
        Assert.Equal(["2010", "2019"], years.EnumerateArray().Select(value => value.GetString()));
        Assert.False(rules.Single(rule => rule.GetProperty("field").GetString() == "watched").GetProperty("value").GetBoolean());
        Assert.True(rules.Single(rule => rule.GetProperty("field").GetString() == "hdr").GetProperty("value").GetBoolean());
        using var next = JsonDocument.Parse(silo.Requests[1].Body);
        Assert.Equal("opaque +/=?&", next.RootElement.GetProperty("cursor").GetString());
    }

    [Fact]
    public async Task PrefixAndSortAreCompositeAndNumberBucketIsZeroThroughNine()
    {
        var filter = new LibraryBrowseFilter().SelectSort(LibrarySortOption.Title).SelectPrefix("#");
        using var silo = new TestSilo(LastPage);
        using var page = await LoadAsync(silo, Library(filter));
        var query = silo.Requests[0].Query;
        Assert.Equal("title", query["sort"]);
        Assert.Equal("0-9", query["name_prefix"]);
        Assert.True(filter.ShowsAlphabet);
        Assert.False(filter.Descending);
        Assert.Equal("0-9", filter.SelectSort(LibrarySortOption.Title).NamePrefix);
        Assert.True(filter.SelectSort(LibrarySortOption.Title).Descending);
        Assert.Equal("Z–A", LibrarySortOption.Title.DirectionLabel(true));
        Assert.Equal("0-9", filter.SelectSort(LibrarySortOption.DateAdded).NamePrefix);
        Assert.Null(filter.SelectPrefix("All").NamePrefix);
        Assert.Null(filter.ApplyFacets(new()).NamePrefix);
    }

    [Fact]
    public void FacetsCountDimensionsAndWatchStatusIsSingleSelect()
    {
        var selection = new LibraryFacetSelection().Toggle(LibraryFacet.Genre, "Drama").Toggle(LibraryFacet.Genre, "Action")
            .Toggle(LibraryFacet.WatchStatus, "watched").Toggle(LibraryFacet.WatchStatus, "in_progress");
        Assert.Equal(2, selection.ActiveCount);
        Assert.Equal("in_progress", Assert.Single(selection.Selected(LibraryFacet.WatchStatus)));
        Assert.Empty(selection.Toggle(LibraryFacet.WatchStatus, "in_progress").Selected(LibraryFacet.WatchStatus));
        Assert.Equal(1, selection.Clear(LibraryFacet.Genre).ActiveCount);
        Assert.True(new LibraryFacetSelection { MatchAll = false }.CanReset);
        Assert.Equal(["Title", "Date Added", "Release Date", "Year", "Content Rating", "Duration", "IMDb Rating", "TMDB Rating", "Resolution",
            "Bitrate", "Progress", "Date Viewed", "Plays"], LibrarySortOption.For("movie").Select(option => option.Label));
    }

    [Theory]
    [InlineData(false, true, false)]
    [InlineData(false, false, true)]
    [InlineData(true, true, true)]
    [InlineData(true, false, true)]
    public void ErrorFilterResetIsAvailableOnlyForLibraryFacetChanges(bool selected, bool matchAll, bool expected)
    {
        var facets = new LibraryFacetSelection { MatchAll = matchAll };
        if (selected) facets = facets.Toggle(LibraryFacet.Genre, "Drama");
        var filter = new LibraryBrowseFilter { Sort = LibrarySortOption.Title, Descending = true, NamePrefix = "T", Facets = facets };
        using var silo = new TestSilo();
        var library = silo.Client.LibraryBrowse;
        var source = new LibraryCatalogSource("Movies", Library(filter), library);
        Assert.Equal(expected, source.CanClearErrorFilters);

        var personal = LibraryCatalogSource.Personal("favorites", library);
        personal.SetFilter(filter);
        Assert.False(personal.CanClearErrorFilters);
        var collection = LibraryCatalogSource.Collection("7", "movie", new("12", "Twelve", null, false), library);
        collection.SetFilter(filter);
        Assert.False(collection.CanClearErrorFilters);
    }

    [Theory]
    [InlineData(HttpStatusCode.BadRequest)]
    [InlineData(HttpStatusCode.NotFound)]
    public async Task ClearingRejectedFacetsDropsPrefixAndPersistsTheExistingSort(HttpStatusCode status)
    {
        var facets = new LibraryFacetSelection { MatchAll = false }.Toggle(LibraryFacet.Genre, "Drama");
        var filter = new LibraryBrowseFilter { Sort = LibrarySortOption.Title, Descending = true, NamePrefix = "T", Facets = facets };
        using var silo = new TestSilo().Enqueue("""{"title":"Rejected filter"}""", status).Enqueue(LastPage);
        var source = new LibraryCatalogSource("Movies", Library(filter), silo.Client.LibraryBrowse);
        var error = await Assert.ThrowsAnyAsync<ApiException>(() => source.LoadAsync(silo));
        Assert.Equal((int)status, error.ResponseStatusCode);
        Assert.Equal("Rejected filter", LibraryBrowseFeed.ErrorMessage(error));
        Assert.True(source.CanClearErrorFilters);

        source.SetFilter(source.Query.Filter.ApplyFacets(new()));
        var restored = LibraryBrowsePreferences.Deserialize(LibraryBrowsePreferences.Serialize(source.Query.Filter), "movie")!;
        Assert.Equal(filter.Sort, restored.Sort);
        Assert.Equal(filter.Descending, restored.Descending);
        Assert.True(restored.Facets.MatchAll);
        Assert.Equal(0, restored.Facets.ActiveCount);
        Assert.False(source.CanClearErrorFilters);
        Assert.Null(source.Query.Filter.NamePrefix);
        Assert.Null(restored.NamePrefix);

        using var page = await source.LoadAsync(silo);
        Assert.Equal("m2", Assert.Single(page.Cards.Ids()));
        Assert.Equal(("POST", "GET", ""), (silo.Requests[0].Method, silo.Requests[1].Method, silo.Requests[1].Body));
        var query = silo.Requests[1].Query;
        Assert.Equal("query", query["source"]);
        Assert.Equal("7", query["library_id"]);
        Assert.Equal("movie", query["type"]);
        Assert.Equal("-title", query["sort"]);
        Assert.False(query.ContainsKey("name_prefix"));
        Assert.False(query.ContainsKey("cursor"));
    }

    [Fact]
    public async Task HiddenOnlyPageIsDrainedAndRepeatedCursorsAreRejected()
    {
        using var silo = new TestSilo("""{"items":[{"content_id":"b","type":"ebook"}],"page":{"has_more":true,"next_cursor":"a"}}""",
            """{"items":[{"content_id":"1","type":"movie"}],"page":{"has_more":true,"next_cursor":"b"}}""",
            """{"items":[{"content_id":"2","type":"movie"}],"page":{"has_more":true,"next_cursor":"a"}}""");
        using var page = await LoadAsync(silo, Library());
        Assert.Equal("1", Assert.Single(page.Cards.Ids()));
        Assert.Equal(2, silo.Requests.Length);
        Assert.Equal("a", silo.Requests[1].Query["cursor"]);
        await Assert.ThrowsAsync<InvalidDataException>(() => LoadAsync(silo, Library(), page));
    }

    [Fact]
    public async Task CursorCannotBeReusedAfterChangingScopePrefixSortOrArtwork()
    {
        using var silo = new TestSilo(MorePage);
        using var first = await LoadAsync(silo, Library());
        foreach (var query in new[]
        {
            Library() with { MediaType = "series" }, Library() with { LibraryId = "8" },
            Library(new LibraryBrowseFilter().SelectPrefix("T")), Library(new LibraryBrowseFilter().SelectSort(LibrarySortOption.Title)),
        })
        {
            await Assert.ThrowsAsync<InvalidOperationException>(() => LoadAsync(silo, query, first));
        }
        await Assert.ThrowsAsync<InvalidOperationException>(() => LoadAsync(silo, Library(), first, ArtworkWidths.Tv1080 with { Poster = 300 }));
        Assert.Single(silo.Requests);
    }

    [Theory]
    [InlineData(null)]
    [InlineData("")]
    [InlineData(" ")]
    public async Task MissingCursorCannotRepeatPageOne(string? cursor)
    {
        var json = JsonSerializer.Serialize(new { items = new[] { new { content_id = "1", type = "movie" } }, page = new { has_more = true, next_cursor = cursor } });
        using var silo = new TestSilo(json);
        await Assert.ThrowsAsync<InvalidDataException>(() => LoadAsync(silo, Library()));
    }

    [Fact]
    public async Task EmptyFilteredResultProbesUnfilteredScopedLibrary()
    {
        using var silo = new TestSilo("""{"items":[],"page":{"has_more":false}}""", LastPage);
        using var page = await LoadAsync(silo, Library(new LibraryBrowseFilter().SelectPrefix("Z")));
        Assert.True(page.LibraryHasItems);
        Assert.Empty(page.Cards.Ids());
        var probe = silo.Requests[1].Query;
        Assert.Equal("movie", probe["type"]);
        Assert.Equal("7", probe["library_id"]);
        Assert.Equal("1", probe["limit"]);
        Assert.False(probe.ContainsKey("name_prefix"));
    }

    [Fact]
    public async Task TechnicalFacetsAreRequestedAndUserCollectionsKeepTheirSource()
    {
        using var silo = new TestSilo("""{"genres":["Drama"],"technical":{"resolutions":["4K"],"audio_languages":["en"]}}""", LastPage);
        var facets = await silo.Client.Grids.FiltersAsync("7");
        Assert.Equal("false", silo.Requests[0].Query["skip_technical"]);
        Assert.Equal("4K", Assert.Single(LibraryFacet.Resolution.Options(facets)).Label);
        using var page = await LoadAsync(silo, Library() with { CollectionId = "12", UserCollection = true, Filter = new() { Sort = LibrarySortOption.CollectionOrder } });
        var query = silo.Requests[1].Query;
        Assert.Equal("user_collection", query["source"]);
        Assert.Equal("12", query["collection_id"]);
        Assert.False(query.ContainsKey("sort"));
    }

    [Fact]
    public async Task CollectionGroupsAndUngroupedAreWovenWithoutLosingUserCollectionKind()
    {
        using var silo = new TestSilo("""{"groups":[{"name":"Last","kind":"regular","sort_order":3,"collections":[{"id":"3","title":"Three"}]},{"name":"Mine","kind":"user_collections","sort_order":1,"collections":[{"id":"1","title":"One","poster_url":"/poster.jpg"}]}],"ungrouped":{"sort_order":2,"collections":[{"id":"2","title":"Two"}]}}""");
        using var page = await silo.Client.Grids.CollectionsAsync("7");
        Assert.Equal(["Mine", "", "Last"], page.Cards!.Rows.Select(row => row.Title));
        Assert.True(page.Cards.Card(0)!.Collection!.UserCollection);
        Assert.Equal(new Uri(silo.Client.Server, "/poster.jpg"), page.Cards.Card(0)!.ImageUrl);
    }

    [Theory]
    [InlineData(0, -1, 0, 0)]
    [InlineData(5, 1, 0, 5)]
    [InlineData(6, -1, 0, 6)]
    [InlineData(5, 0, 1, 5)]
    [InlineData(4, 0, 1, 4)]
    [InlineData(3, 0, 1, 9)]
    [InlineData(9, 0, -1, 3)]
    [InlineData(9, 1, 0, 9)]
    public void GridMovesNeverWrapOrShiftColumnsAtAnIncompleteEdge(int index, int horizontal, int vertical, int expected) =>
        Assert.Equal(expected, LibraryGridNavigation.Move(index, 10, horizontal, vertical));

    [Fact]
    public async Task SharedGridAdapterKeepsLibraryQueryAndCursorFencing()
    {
        using var silo = new TestSilo(MorePage, LastPage);
        var source = new LibraryCatalogSource("Movies", Library(), silo.Client.LibraryBrowse);
        using var first = await source.LoadAsync(silo);
        var other = new LibraryCatalogSource("Other", Library() with { LibraryId = "8" }, silo.Client.LibraryBrowse);
        await Assert.ThrowsAsync<InvalidOperationException>(() => other.LoadAsync(silo, before: first));
        source.SetFilter(new LibraryBrowseFilter().SelectSort(LibrarySortOption.Title));
        await Assert.ThrowsAsync<InvalidOperationException>(() => source.LoadAsync(silo, before: first));
        using var reloaded = await source.LoadAsync(silo);
        Assert.Equal("m2", Assert.Single(reloaded.Cards.Ids()));
        Assert.Equal("title", silo.Requests[1].Query["sort"]);
        Assert.False(silo.Requests[1].Query.ContainsKey("cursor"));
    }

    [Fact]
    public void PagingThresholdAndPreferencesMatchOfficialDefaults()
    {
        Assert.False(LibraryGridNavigation.IsNearEnd(51, 100));
        Assert.True(LibraryGridNavigation.IsNearEnd(52, 100));
        var filter = new LibraryBrowseFilter().SelectSort(LibrarySortOption.Title).SelectPrefix("T")
            .ApplyFacets(new LibraryFacetSelection { MatchAll = false }.Toggle(LibraryFacet.Genre, "Sci-Fi & Fantasy"));
        var saved = LibraryBrowsePreferences.Serialize(filter with { NamePrefix = "T" });
        var restored = LibraryBrowsePreferences.Deserialize(saved, "movie")!;
        Assert.Null(restored.NamePrefix);
        Assert.Equal(LibrarySortOption.Title, restored.Sort);
        Assert.False(restored.Descending);
        Assert.False(restored.Facets.MatchAll);
        Assert.Equal("Sci-Fi & Fantasy", Assert.Single(restored.Facets.Selected(LibraryFacet.Genre)));
        Assert.Null(LibraryBrowsePreferences.Deserialize("invalid", "movie"));
    }
}
