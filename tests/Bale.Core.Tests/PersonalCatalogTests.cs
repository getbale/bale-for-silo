using System.Text.Json;
using Bale.Core.Browse;

namespace Bale.Core.Tests;

public class PersonalCatalogTests
{
    [Fact]
    public void PersonalSortOptionsMatchTheOfficialSavedLists()
    {
        // TvLibrarySortOption.availableForPersonalList (a60dac2d0): Recently Saved, then every field
        // except the per-viewer ones; Rotten Tomatoes only while shown.
        Assert.Equal(["Recently Saved", "Title", "Date Added", "Release Date", "Latest Episode Air Date", "Latest Episode Added", "Year",
                "Content Rating", "Duration", "IMDb Rating", "TMDB Rating", "Resolution", "Bitrate", "Author", "Narrator", "Series"],
            LibrarySortOption.ForPersonal().Select(sort => sort.Label));
        Assert.Equal(["", "title", "added_at", "release_date", "last_air_date", "latest_episode_added", "year", "content_rating", "runtime",
                "rating_imdb", "rating_tmdb", "resolution", "bitrate", "author", "narrator", "series"],
            LibrarySortOption.ForPersonal().Select(sort => sort.Field));
        Assert.Equal("Default", LibrarySortOption.ListOrder.DirectionLabel(true));
        Assert.Equal("Default", LibrarySortOption.ListOrder.DirectionLabel(false));
        Assert.False(new LibraryBrowseFilter().SelectSort(LibrarySortOption.ListOrder).Descending);
    }

    [Theory]
    [InlineData("watchlist", "Watchlist", "Watchlist is empty")]
    [InlineData("favorites", "Favorites", "No favorites")]
    public async Task SavedListsUseCrossLibraryCatalogInStoredOrder(string kind, string title, string empty)
    {
        using var silo = new TestSilo(
            """{"items":[{"content_id":"b","title":"Two","type":"series"},{"content_id":"a","title":"One","type":"movie"}],"total":3,"page":{"has_more":true,"next_cursor":"opaque +/=?&"}}""",
            """{"items":[{"content_id":"c","type":"movie"}],"total":3,"page":{"has_more":false}}""");
        var source = LibraryCatalogSource.Personal(kind, silo.Client.LibraryBrowse);
        var widths = ArtworkWidths.Tv1080 with { Poster = 276 };
        using var first = await source.LoadAsync(silo, widths);
        using var second = await source.LoadAsync(silo, widths, first);
        Assert.Equal(title, source.Title);
        Assert.Equal(empty, source.EmptyState.Title);
        Assert.Equal(["b", "a"], first.Cards.Ids());
        Assert.Equal("c", Assert.Single(second.Cards.Ids()));
        Assert.Null(second.Next);
        Assert.Equal(3, source.Total);
        var query = silo.Requests[0].Query;
        Assert.EndsWith("/catalog", silo.Requests[0].Path);
        Assert.Equal(kind, query["source"]);
        Assert.Equal("40", query["limit"]);
        Assert.Equal("276", query["poster_width"]);
        foreach (var key in new[] { "library_id", "type", "sort", "order", "offset", "seek", "cursor" }) Assert.False(query.ContainsKey(key));
        Assert.Equal("opaque +/=?&", silo.Requests[1].Query["cursor"]);
        Assert.False(source.ShowsAlphabet);
    }

    [Theory]
    [InlineData("watchlist")]
    [InlineData("favorites")]
    public async Task SavedListFiltersAndFacetsKeepPersonalSource(string kind)
    {
        using var silo = new TestSilo("""{"genres":["Drama"]}""", """{"items":[],"total":0,"page":{"has_more":false}}""");
        var source = LibraryCatalogSource.Personal(kind, silo.Client.LibraryBrowse);
        Assert.Equal(["Drama"], (await source.FiltersAsync(silo.Client.Grids)).Genres);
        Assert.Equal(kind, silo.Requests[0].Query["source"]);
        Assert.Equal("false", silo.Requests[0].Query["skip_technical"]);
        source.SetFilter(source.Query.Filter.SelectSort(LibrarySortOption.Title)
            .ApplyFacets(new LibraryFacetSelection().Toggle(LibraryFacet.Genre, "Drama")));
        using var page = await source.LoadAsync(silo);
        Assert.Empty(page.Cards.Ids());
        Assert.Null(page.Next);
        Assert.Equal(2, silo.Requests.Length); // No unrelated unfiltered library probe.
        Assert.Equal("POST", silo.Requests[1].Method);
        using var document = JsonDocument.Parse(silo.Requests[1].Body);
        var body = document.RootElement;
        Assert.Equal(kind, body.GetProperty("source").GetString());
        Assert.Equal("title", body.GetProperty("sort").GetString());
        Assert.Equal("asc", body.GetProperty("order").GetString());
        Assert.Equal(40, body.GetProperty("limit").GetInt32());
        Assert.False(source.ShowsAlphabet); // Personal grids never get the library-only A–Z edge.
    }

    [Fact]
    public void InlineFavoritesSharesControlsButNeverNarrowsTheProfileRoute()
    {
        // TvPersonalScreens.kt shares the controls holder, not TvFavoritesInline's media kind.
        using var silo = new TestSilo();
        var fullScreen = LibraryCatalogSource.Personal("favorites", silo.Client.LibraryBrowse);
        var inline = fullScreen.ForInlineFavorites();
        Assert.Equal("movie", inline.Query.MediaType);
        Assert.Equal(MediaGridEmptyState.FavoriteMovies, inline.EmptyState);

        inline.SetFilter(inline.Query.Filter.SelectSort(LibrarySortOption.ForPersonal().Single(sort => sort.Field == "year"))
            .ApplyFacets(new LibraryFacetSelection().Toggle(LibraryFacet.Genre, "Drama")));
        inline.SetFavoriteMediaType("series");
        Assert.Equal(inline.Query.Filter, fullScreen.Query.Filter);
        // A filter that hides every favorite reads as a no-match, whichever media kind is picked.
        Assert.Equal(MediaGridEmptyState.NoMatches, inline.EmptyState);
        Assert.Null(fullScreen.Query.MediaType);
        Assert.Equal(MediaGridEmptyState.NoMatches, fullScreen.EmptyState);

        fullScreen.SetFilter(fullScreen.Query.Filter.SelectSort(LibrarySortOption.Title));
        Assert.Equal(fullScreen.Query.Filter, inline.Query.Filter);
        Assert.Equal("series", inline.Query.MediaType);
        // FavoritesView.swift:594-615: only the inline media kind narrows the unfiltered copy.
        fullScreen.SetFilter(fullScreen.Query.Filter.ApplyFacets(new()));
        Assert.Equal(MediaGridEmptyState.FavoriteSeries, inline.EmptyState);
        Assert.Equal(MediaGridEmptyState.Favorites, fullScreen.EmptyState);
        var freshEntry = fullScreen.ForInlineFavorites();
        Assert.Equal("movie", freshEntry.Query.MediaType);
        Assert.Equal(fullScreen.Query.Filter, freshEntry.Query.Filter);
        Assert.False(inline.ShowsAlphabet);
    }

    [Fact]
    public async Task InlineFavoritesMediaChangesRestartPagingWithoutLeakingToFullScreen()
    {
        using var silo = new TestSilo(
            """{"items":[{"content_id":"m","type":"movie"}],"total":2,"page":{"has_more":true,"next_cursor":"movies"}}""",
            """{"items":[{"content_id":"s","type":"series"}],"total":1,"page":{"has_more":false}}""",
            """{"items":[{"content_id":"m","type":"movie"},{"content_id":"s","type":"series"}],"total":2,"page":{"has_more":false}}""");
        var fullScreen = LibraryCatalogSource.Personal("favorites", silo.Client.LibraryBrowse);
        var inline = fullScreen.ForInlineFavorites();
        using var first = await inline.LoadAsync(silo);
        Assert.Equal(2, inline.Total);
        Assert.Equal("movie", silo.Requests[0].Query["type"]);

        inline.SetFavoriteMediaType("series");
        Assert.Null(inline.Total);
        await Assert.ThrowsAsync<InvalidOperationException>(() => inline.LoadAsync(silo, before: first));
        using var series = await inline.LoadAsync(silo);
        Assert.Equal("s", Assert.Single(series.Cards.Ids()));
        Assert.Equal(1, inline.Total);
        Assert.Equal("series", silo.Requests[1].Query["type"]);

        using var all = await fullScreen.LoadAsync(silo);
        Assert.Equal(["m", "s"], all.Cards.Ids());
        Assert.False(silo.Requests[2].Query.ContainsKey("type"));
        Assert.All(silo.Requests, request => Assert.Equal("favorites", request.Query["source"]));
    }

    [Theory]
    [InlineData("movie")]
    [InlineData("series")]
    public async Task InlineFavoritesFacetsKeepMediaTypeAndSharedControlChangesInvalidateCounts(string mediaType)
    {
        using var silo = new TestSilo("""{"items":[],"total":0,"page":{"has_more":false}}""");
        var fullScreen = LibraryCatalogSource.Personal("favorites", silo.Client.LibraryBrowse);
        var inline = fullScreen.ForInlineFavorites();
        inline.SetFavoriteMediaType(mediaType);
        inline.SetFilter(inline.Query.Filter.SelectSort(LibrarySortOption.ForPersonal().Single(sort => sort.Field == "year"))
            .ApplyFacets(new LibraryFacetSelection().Toggle(LibraryFacet.Genre, "Drama")));
        using var page = await inline.LoadAsync(silo);
        Assert.Equal(0, inline.Total);
        var request = Assert.Single(silo.Requests);
        Assert.Equal("POST", request.Method);
        using var document = JsonDocument.Parse(request.Body);
        Assert.Equal("favorites", document.RootElement.GetProperty("source").GetString());
        Assert.Equal(mediaType, document.RootElement.GetProperty("type").GetString());
        Assert.Equal("year", document.RootElement.GetProperty("sort").GetString());
        Assert.Null(fullScreen.Query.MediaType);

        fullScreen.SetFilter(fullScreen.Query.Filter.SelectSort(LibrarySortOption.Title));
        Assert.Equal(LibrarySortOption.Title, inline.Query.Filter.Sort);
        Assert.Null(inline.Total);
        Assert.Null(inline.LibraryHasItems);
    }

    [Theory]
    [InlineData("watchlist")]
    [InlineData("favorites")]
    [InlineData("history")]
    public async Task EmptyPersonalListsFinishWithoutContinuation(string kind)
    {
        using var silo = new TestSilo("""{"items":[],"page":{"has_more":false}}""");
        ICatalogGridSource source = kind == "history" ? new HistoryCatalogSource() : LibraryCatalogSource.Personal(kind, silo.Client.LibraryBrowse);
        using var page = await source.LoadAsync(silo);
        Assert.Empty(page.Cards.Ids());
        Assert.Null(page.Next);
        Assert.Single(silo.Requests);
    }

    [Fact]
    public async Task HistoryUsesChronologicalEndpointAndDeduplicatesAcrossEmptyPages()
    {
        using var silo = new TestSilo("""{"items":[],"page":{"has_more":true,"next_cursor":"empty"}}""",
            """{"items":[{"content_id":"s","type":"series","title":"Series","poster_url":"/series.jpg","watch":{"media_item_id":"episode-2","watched_at":"2026-01-02T00:00:00Z","duration_seconds":60,"completed":true}}],"page":{"has_more":true,"next_cursor":"opaque +/=?&"}}""",
            """{"items":[{"content_id":"s","type":"series"},{"content_id":"book","type":"ebook"}],"page":{"has_more":true,"next_cursor":"duplicates"}}""",
            """{"items":[{"content_id":"m","type":"movie","title":"Older"}],"page":{"has_more":false}}""");
        var source = new HistoryCatalogSource();
        using var first = await source.LoadAsync(silo);
        using var second = await source.LoadAsync(silo, before: first);
        Assert.Equal("s", Assert.Single(first.Cards.Ids())); // Navigate to the card, not the episode watch witness.
        Assert.Equal(new Uri(silo.Client.Server, "/series.jpg"), first.Cards!.Card(0)!.ImageUrl);
        Assert.Equal("m", Assert.Single(second.Cards.Ids()));
        Assert.Null(second.Next);
        Assert.Equal("Watch History", source.Title);
        Assert.Equal(MediaGridEmptyState.History, source.EmptyState);
        Assert.Equal(4, silo.Requests.Length);
        var query = silo.Requests[0].Query;
        Assert.EndsWith("/history", silo.Requests[0].Path);
        Assert.Equal("40", query["limit"]);
        Assert.Equal("208", query["poster_width"]);
        foreach (var key in new[] { "source", "sort", "offset", "cursor" }) Assert.False(query.ContainsKey(key));
        Assert.Equal("empty", silo.Requests[1].Query["cursor"]);
        Assert.Equal("opaque +/=?&", silo.Requests[2].Query["cursor"]);
        Assert.Equal("duplicates", silo.Requests[3].Query["cursor"]);
    }

    [Theory]
    [InlineData("", true)]
    [InlineData("unexpected", false)]
    public async Task InvalidHistoryContinuationIsRejected(string cursor, bool hasMore)
    {
        var json = JsonSerializer.Serialize(new { items = Array.Empty<object>(), page = new { has_more = hasMore, next_cursor = cursor } });
        using var silo = new TestSilo(json);
        await Assert.ThrowsAsync<InvalidDataException>(() => new HistoryCatalogSource().LoadAsync(silo));
    }

    [Fact]
    public async Task HistoryRejectsRepeatedForeignAndChangedArtworkContinuations()
    {
        const string page = """{"items":[{"content_id":"m","type":"movie"}],"page":{"has_more":true,"next_cursor":"same"}}""";
        using var silo = new TestSilo(page, page);
        var source = new HistoryCatalogSource();
        using var first = await source.LoadAsync(silo);
        var watchlist = LibraryCatalogSource.Personal("watchlist", silo.Client.LibraryBrowse);
        await Assert.ThrowsAsync<InvalidOperationException>(() => watchlist.LoadAsync(silo, before: first));
        await Assert.ThrowsAsync<InvalidOperationException>(() => source.LoadAsync(silo, ArtworkWidths.Tv1080 with { Poster = 300 }, first));
        await Assert.ThrowsAsync<InvalidDataException>(() => source.LoadAsync(silo, before: first));
        Assert.Equal(2, silo.Requests.Length);
    }

    [Fact]
    public async Task CancelledHistoryNeverSendsARequest()
    {
        using var silo = new TestSilo();
        using var cancellation = new CancellationTokenSource();
        cancellation.Cancel();
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => new HistoryCatalogSource().LoadAsync(silo, cancellationToken: cancellation.Token));
        Assert.Empty(silo.Requests);
    }
}
