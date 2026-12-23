using System.Text.Json;
using Bale.Core.Api.Models;
using Bale.Core.Browse;
using Bale.Core.Connection;
using UserLibrary = Bale.Core.Profiles.UserLibrary;

namespace Bale.Core.Tests;

public class SearchFeedTests
{
    private static Task<GridPageResult> SearchAsync(TestSilo silo, string query = "x", string? type = null, bool showAudiobooks = false,
        GridPageResult? before = null, CancellationToken cancellationToken = default) =>
        silo.Client.Grids.SearchAsync(query, type, showAudiobooks, ArtworkWidths.Tv1080, before?.Next, cancellationToken: cancellationToken);

    /// <summary>The people of a search in both scopes, which are asked for at once: <paramref name="scopes"/> answers each.</summary>
    private static async Task<IReadOnlyList<SearchPerson>> PeopleOfBothScopesAsync(string query, Func<string, (int Status, string Json)> scopes)
    {
        using var server = new LoopbackApiServer(request => request.Path.EndsWith("/capabilities", StringComparison.Ordinal)
            ? (200, """{"people_media_scope":true}""") : scopes(request.Query["media_scope"]));
        using var client = new SiloClient(server.Uri, new ClientIdentity("d", "Test Xbox", "xbox", "Bale"));
        return await client.Grids.SearchPeopleAsync(query, showAudiobooks: true);
    }

    [Fact]
    public async Task SearchUsesFortyItemCursorPagesAndPreservesServerTotals()
    {
        using var silo = new TestSilo(
            """{"items":[{"content_id":"m1","type":"movie","title":"One"}],"total":1200,"total_exact":false,"page":{"has_more":true,"next_cursor":"opaque +/=?&"}}""",
            """{"items":[{"content_id":"m2","type":"movie","title":"Two"}],"total":2,"total_exact":true,"page":{"has_more":false}}""");

        using var first = await SearchAsync(silo, " x ", "movie");
        using var last = await SearchAsync(silo, "x", "movie", before: first);

        Assert.Equal("m1", Assert.Single(first.Cards.Ids()));
        Assert.Equal(1200, first.Total);
        Assert.False(first.TotalExact);
        Assert.NotNull(first.Next);
        Assert.Equal("m2", Assert.Single(last.Cards.Ids()));
        Assert.Equal(2, last.Total);
        Assert.True(last.TotalExact);
        Assert.Null(last.Next);
        var initialQuery = silo.Requests[0].Query;
        Assert.Equal("query", initialQuery["source"]);
        Assert.Equal("x", initialQuery["q"]);
        Assert.Equal("movie", initialQuery["type"]);
        Assert.Equal("40", initialQuery["limit"]);
        Assert.Equal("208", initialQuery["poster_width"]);
        Assert.Equal("372", initialQuery["still_width"]);
        Assert.False(initialQuery.ContainsKey("cursor"));
        Assert.False(initialQuery.ContainsKey("seek"));
        Assert.Equal("opaque +/=?&", silo.Requests[1].Query["cursor"]);
    }

    [Fact]
    public async Task AllDrainsHiddenOnlyPagesWithoutUsingAnOffset()
    {
        using var silo = new TestSilo(
            """{"items":[{"content_id":"b","type":"ebook"},{"content_id":"a","type":"audiobook"}],"page":{"has_more":true,"next_cursor":"next"}}""",
            """{"items":[{"content_id":"e","type":"episode","title":"Pilot","series_title":"Series","year":2025,"series_poster_url":"/art/series.jpg"}],"total":3,"total_exact":true,"page":{"has_more":false}}""");

        using var page = await SearchAsync(silo, "p");

        Assert.Equal("e", Assert.Single(page.Cards.Ids()));
        var card = page.Cards!.Card(0)!;
        Assert.Equal("Pilot", card.Title);
        Assert.Equal(["2025"], card.Metadata!.Leading);
        Assert.Equal(new Uri(silo.Client.Server, "/art/series.jpg"), card.ImageUrl);
        Assert.Null(page.Next);
        Assert.Equal(2, silo.Requests.Length);
        Assert.Equal("next", silo.Requests[1].Query["cursor"]);
        Assert.False(silo.Requests[0].Query.ContainsKey("type"));
    }

    [Fact]
    public async Task AudiobooksAreVisibleOnlyWhenEnabledAndReadingIsAlwaysHidden()
    {
        const string response = """{"items":[{"content_id":"a","type":"audiobook"},{"content_id":"b","type":"manga"},{"content_id":"c","type":"comic"}],"page":{"has_more":false}}""";
        using var silo = new TestSilo(response, response);

        using var hidden = await SearchAsync(silo, "a");
        using var shown = await SearchAsync(silo, "a", showAudiobooks: true);

        Assert.Empty(hidden.Cards.Ids());
        Assert.Equal("a", Assert.Single(shown.Cards.Ids()));
    }

    [Theory]
    [InlineData(null)]
    [InlineData("")]
    [InlineData(" ")]
    public async Task MissingCursorIsRejectedInsteadOfRepeatingTheFirstPage(string? cursor)
    {
        using var silo = new TestSilo(JsonSerializer.Serialize(new
        {
            items = new[] { new { content_id = "m", type = "movie" } },
            page = new { has_more = true, next_cursor = cursor },
        }));

        await Assert.ThrowsAsync<InvalidDataException>(() => SearchAsync(silo));
    }

    [Fact]
    public async Task ContinuationRejectsNonconsecutiveCursorLoops()
    {
        using var silo = new TestSilo(
            """{"items":[{"content_id":"1","type":"movie"}],"page":{"has_more":true,"next_cursor":"a"}}""",
            """{"items":[{"content_id":"2","type":"movie"}],"page":{"has_more":true,"next_cursor":"b"}}""",
            """{"items":[{"content_id":"3","type":"movie"}],"page":{"has_more":true,"next_cursor":"a"}}""");

        using var first = await SearchAsync(silo);
        using var second = await SearchAsync(silo, before: first);
        await Assert.ThrowsAsync<InvalidDataException>(() => SearchAsync(silo, before: second));
    }

    [Fact]
    public async Task EmptyRawPageStopsPagingEvenIfServerClaimsMore()
    {
        using var silo = new TestSilo("""{"items":[],"page":{"has_more":true}}""");

        using var page = await SearchAsync(silo);

        Assert.Empty(page.Cards.Ids());
        Assert.Null(page.Next);
    }

    [Fact]
    public async Task CanceledSearchDoesNotSendARequest()
    {
        using var silo = new TestSilo();
        using var cancellation = new CancellationTokenSource();
        cancellation.Cancel();

        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => SearchAsync(silo, cancellationToken: cancellation.Token));
        Assert.Empty(silo.Requests);
    }

    [Fact]
    public async Task PeopleAreNeverRequestedWithoutAccessScopedSearchSupport()
    {
        using var silo = new TestSilo("""{"people_media_scope":false}""");

        Assert.Empty(await silo.Client.Grids.SearchPeopleAsync("Nolan"));
        Assert.EndsWith("/catalog/search/capabilities", Assert.Single(silo.Requests).Path);
    }

    [Theory]
    [InlineData("movie")]
    [InlineData("series")]
    [InlineData("audiobook")]
    public async Task PeopleUseTheSelectedMediaScope(string type)
    {
        using var silo = new TestSilo("""{"people_media_scope":true}""",
            """{"items":[{"id":"7","name":"Nolan","photo_url":"/art/person.jpg"}]}""");

        var person = Assert.Single(await silo.Client.Grids.SearchPeopleAsync(" Nolan ", type));

        Assert.Equal("Nolan", person.Name);
        Assert.Equal(new Uri(silo.Client.Server, "/art/person.jpg"), person.PhotoUrl);
        Assert.Equal(type, silo.Requests[1].Query["media_scope"]);
        Assert.Equal("Nolan", silo.Requests[1].Query["q"]);
        Assert.Equal("20", silo.Requests[1].Query["limit"]);
    }

    [Fact]
    public async Task AllPeopleMergeVideoAndAudiobooksAndRecheckCapabilitiesEachTime()
    {
        var supported = true;
        using var server = new LoopbackApiServer(request => (200, request.Query.GetValueOrDefault("media_scope") switch
        {
            null => supported ? """{"people_media_scope":true}""" : """{"people_media_scope":false}""",
            "video" => """{"items":[{"id":"1","name":"Other"},{"id":"2","name":"Nolan"}]}""",
            _ => """{"items":[{"id":"2","name":"Nolan"},{"id":"3","name":"Another"}]}""",
        }));
        using var client = new SiloClient(server.Uri, new ClientIdentity("d", "Test Xbox", "xbox", "Bale"));

        var people = await client.Grids.SearchPeopleAsync("nolan", showAudiobooks: true);
        supported = false;
        var afterAccessChange = await client.Grids.SearchPeopleAsync("nolan", showAudiobooks: true);

        Assert.Equal(["2", "3", "1"], people.Select(person => person.Id));
        Assert.Equal(["audiobook", "video"], server.Requests.Skip(1).Take(2).Select(request => request.Query["media_scope"]).Order());
        Assert.Empty(afterAccessChange);
        Assert.Equal(4, server.Requests.Length);
    }

    [Fact]
    public async Task FailedPeopleScopeDoesNotDiscardTheOtherScopeOrReorderItsRanking() =>
        Assert.Equal(["9", "2"], (await PeopleOfBothScopesAsync("x", scope => scope == "video" ? (403, """{"title":"Forbidden","status":403}""")
            : (200, """{"items":[{"id":"9","name":"Zed"},{"id":"2","name":"Alpha"}]}"""))).Select(person => person.Id));

    [Fact]
    public async Task PartialPeopleEnvelopeIsNotPresentedAsACompleteRow()
    {
        using var silo = new TestSilo("""{"people_media_scope":true}""",
            """{"items":[{"id":"1","name":"Hidden"}],"page":{"has_more":true,"next_cursor":"next"}}""");

        Assert.Empty(await silo.Client.Grids.SearchPeopleAsync("x"));
    }

    [Fact]
    public async Task MultiScopePeopleRankExactNamesAndNumericIdsBeforeLimiting()
    {
        static object Person(string id, string name) => new { id, name };
        var people = await PeopleOfBothScopesAsync(" nolan ", scope => (200, JsonSerializer.Serialize(new
        {
            items = scope == "video" ? [Person("10", "Nolan"), Person("2", "nolan"), Person("3", "Alpha")]
                : new[] { Person("2", "nolan"), Person("1", " Nolan ") }
                    .Concat(Enumerable.Range(20, 30).Select(id => Person(id.ToString(), "Zed"))).ToArray(),
        })));

        Assert.Equal(["1", "2", "10", "3"], people.Take(4).Select(person => person.Id));
        Assert.Equal(20, people.Count);
        Assert.Equal(20, people.Select(person => person.Id).Distinct().Count());
    }
}

public sealed class SearchResultsTests : IDisposable
{
    private readonly TestGridPages _pages = new();

    public void Dispose() => _pages.Dispose();

    /// <summary>A page with these titles, out of many more than the list has.</summary>
    private Task<GridPageResult> PageAsync(bool more, params string[] titles) => _pages.PageAsync(titles, more ? "next" : null, total: 9999);

    private static void AssertGoesOnAfter(GridPageResult page, SearchRequest? request) =>
        Assert.True(JsonElement.DeepEquals(page.Next!.Next, request!.Read.After!.Next));

    [Fact]
    public async Task LeavingSearchInvalidatesPendingResultsWithoutLosingPagingOnReturn()
    {
        using var state = new SearchResults();
        var initial = state.BeginSearch("x", SearchMediaFilter.All)!;
        state.StopLoading();
        Assert.False(state.IsSearching);
        using var late = await PageAsync(false, "late");
        Assert.False(state.ApplyPage(initial, late));
        Assert.False(state.ApplyPeople(initial.Read.Generation, []));

        var current = state.BeginSearch("y", SearchMediaFilter.All)!;
        using var kept = await PageAsync(true, "kept");
        state.ApplyPage(current, kept);
        var pending = state.BeginMore()!;
        state.StopLoading();
        Assert.False(state.IsLoadingMore);
        Assert.False(state.ApplyPage(pending, late));
        Assert.False(state.Fail(pending, new OperationCanceledException()));
        Assert.Equal(["kept"], state.Cards.Ids());
        AssertGoesOnAfter(kept, state.BeginMore());
    }

    [Fact]
    public async Task AppendingDeduplicatesWithoutReplacingExistingCardsAndCountsVisibleAllResults()
    {
        using var state = new SearchResults();
        var first = state.BeginSearch("x", SearchMediaFilter.All)!;
        using var one = await PageAsync(true, "1", "2");
        Assert.True(state.ApplyPage(first, one));
        Assert.Equal("2+ results", state.Status);
        // Marks the card, so that another one of the same title would show.
        state.SetFlags(new("1", InWatchlist: true, Favorite: false, Played: false, ClearProgress: false));
        var more = state.BeginMore()!;
        Assert.Null(state.BeginMore());

        using var two = await PageAsync(false, "1", "3");
        Assert.True(state.ApplyPage(more, two));

        Assert.Equal(["1", "2", "3"], state.Cards.Ids());
        Assert.True(state.Cards!.Card(0)!.InWatchlist);
        Assert.Equal(3, state.Total);
        Assert.True(state.TotalExact);
        Assert.Equal("3 results", state.Status);
        Assert.False(state.HasMore);
        Assert.Null(state.BeginMore());
    }

    [Fact]
    public async Task QueryEditInvalidatesOldPagesAndPeopleBeforeTheNextDebounceStarts()
    {
        using var state = new SearchResults();
        using var old = await PageAsync(true, "1");
        state.ApplyPage(state.BeginSearch("old", SearchMediaFilter.All)!, old);
        var more = state.BeginMore()!;

        state.ChangeQuery("new", SearchMediaFilter.All);

        using var stale = await PageAsync(false, "stale");
        Assert.False(state.ApplyPage(more, stale));
        Assert.False(state.ApplyPeople(more.Read.Generation, [new SearchPerson("7", "Stale", null)]));
        Assert.False(state.Fail(more, new HttpRequestException()));
        Assert.Equal(["1"], state.Cards.Ids());
        Assert.Empty(state.People);
        Assert.Null(state.BeginMore());
        Assert.False(state.IsLoadingMore);
        Assert.Null(state.Error);
    }

    [Fact]
    public async Task ANewQueriesFirstPageReplacesTheTitlesThatStayedMeanwhile()
    {
        using var state = new SearchResults();
        using var old = await PageAsync(true, "1", "2");
        state.ApplyPage(state.BeginSearch("old", SearchMediaFilter.All)!, old);
        var cards = state.Cards;

        var request = state.BeginSearch("new", SearchMediaFilter.All)!;

        Assert.False(request.Read.Append);
        Assert.Null(request.Read.After);
        Assert.True(state.IsSearching);
        Assert.Same(cards, state.Cards);
        Assert.False(state.HasMore);
        using var found = await PageAsync(false, "3");
        Assert.True(state.ApplyPage(request, found));
        Assert.Equal(["3"], state.Cards.Ids());
        Assert.Equal("1 result", state.Status);
    }

    [Fact]
    public async Task FilterEditRejectsBothSuccessAndErrorFromThePreviousSearch()
    {
        using var state = new SearchResults();
        var old = state.BeginSearch("x", SearchMediaFilter.All)!;
        var current = state.BeginSearch("x", SearchMediaFilter.Movies)!;

        using var stale = await PageAsync(false, "old");
        Assert.False(state.ApplyPage(old, stale));
        Assert.False(state.Fail(old, new HttpRequestException()));
        Assert.True(state.IsSearching);
        Assert.Equal("Searching…", state.Status);
        using var found = await _pages.PageAsync(["new"], total: 1200);
        Assert.True(state.ApplyPage(current, found));
        Assert.Equal("About 1200 results", state.Status);
    }

    [Fact]
    public async Task BlankQueryClearsEverySectionAndAnyNonblankQueryCanSearch()
    {
        using var state = new SearchResults();
        var first = state.BeginSearch(" x ", SearchMediaFilter.All)!;
        Assert.Equal("x", first.Query);
        using var found = await PageAsync(true, "1");
        state.ApplyPage(first, found);
        state.ApplyPeople(first.Read.Generation, [new SearchPerson("7", "X", null)]);

        Assert.Null(state.BeginSearch(" \t ", SearchMediaFilter.All));
        Assert.Null(state.Cards);
        Assert.Equal(0, state.Count);
        Assert.Empty(state.People);
        Assert.Null(state.Status);
        Assert.False(state.IsSearching);
        Assert.False(state.IsLoadingMore);
        Assert.False(state.HasMore);
        Assert.Equal(0, state.Total);
        Assert.Null(state.Error);
    }

    [Fact]
    public async Task FailedSearchHasRecoverableFeedbackDistinctFromNoMatches()
    {
        using var state = new SearchResults();
        var request = state.BeginSearch(" missing title ", SearchMediaFilter.Movies)!;
        Assert.Null(state.Feedback([SearchMediaFilter.All, SearchMediaFilter.Movies]));

        Assert.True(state.Fail(request, new HttpRequestException("private request URL")));
        Assert.Equal(new SearchFeedback("Search is unavailable", "Unable to connect to the server.", "Try again"),
            state.Feedback([SearchMediaFilter.All, SearchMediaFilter.Movies]));
        Assert.Equal("Couldn't update results", state.Status);
        Assert.Equal(SearchContentTarget.Retry, state.FirstContentTarget);

        // TvSearchViewModel.kt submitSearch restarts the same query and media type, not loadMore.
        var retry = state.BeginSearch(state.Query, state.Filter)!;
        Assert.Equal(request.Query, retry.Query);
        Assert.Equal(request.Type, retry.Type);
        Assert.True(retry.Read.Generation > request.Read.Generation);
        Assert.Null(retry.Read.After);
        Assert.False(retry.Read.Append);
        Assert.True(state.IsSearching);
        Assert.Null(state.Error);
        Assert.Null(state.Feedback([SearchMediaFilter.All, SearchMediaFilter.Movies]));
        Assert.False(state.Fail(request, new Exception()));
        Assert.False(state.ApplyPeople(request.Read.Generation, [new SearchPerson("stale", "Stale", null)]));

        using var none = await _pages.PageAsync([], total: 0, totalExact: true);
        Assert.True(state.ApplyPage(retry, none));
        Assert.Equal(new SearchFeedback("No matches for “missing title”", "Try a shorter title or a different filter."),
            state.Feedback([SearchMediaFilter.All, SearchMediaFilter.Movies]));
        Assert.Equal("No results", state.Status);
        Assert.Equal(SearchContentTarget.Filters, state.FirstContentTarget);
    }

    [Fact]
    public void BlankFeedbackKeepsTheOfficialTitleAndLibraryDerivedDescription()
    {
        using var state = new SearchResults();
        Assert.Equal(new SearchFeedback("Search your library", "Find your library in one place."),
            state.Feedback([SearchMediaFilter.All]));
        Assert.Equal(new SearchFeedback("Search your library", "Find movies and series in one place."),
            state.Feedback([SearchMediaFilter.All, SearchMediaFilter.Movies, SearchMediaFilter.Series]));
        Assert.Equal(new SearchFeedback("Search your library", "Find audiobooks in one place."),
            state.Feedback([SearchMediaFilter.All, SearchMediaFilter.Audiobooks]));
    }

    [Fact]
    public async Task PeopleOnlyAnswersHideNoMatchesButNeverHideTitleSearchErrors()
    {
        using var state = new SearchResults();
        var request = state.BeginSearch("Nolan", SearchMediaFilter.All)!;
        using var none = await _pages.PageAsync([], total: 0, totalExact: true);
        state.ApplyPage(request, none);
        state.ApplyPeople(request.Read.Generation, [new SearchPerson("7", "Nolan", null)]);
        Assert.Null(state.Feedback([SearchMediaFilter.All]));
        Assert.Equal("No matching titles", state.Status);

        var again = state.BeginSearch("Nolan", SearchMediaFilter.All)!;
        state.ApplyPeople(again.Read.Generation, [new SearchPerson("7", "Nolan", null)]);
        state.Fail(again, new Problem { Detail = "Try later." });
        Assert.Equal(new SearchFeedback("Search is unavailable", "Try later.", "Try again"),
            state.Feedback([SearchMediaFilter.All]));
        Assert.Equal(SearchContentTarget.People, state.FirstContentTarget);
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public async Task PeopleAndTitlesOfAQueryArriveInAnyOrder(bool peopleFirst)
    {
        using var state = new SearchResults();
        var request = state.BeginSearch("x", SearchMediaFilter.All)!;
        using var found = await PageAsync(false, "1");
        SearchPerson[] people = [new("7", "X", null)];

        if (peopleFirst) Assert.True(state.ApplyPeople(request.Read.Generation, people));
        Assert.True(state.ApplyPage(request, found));
        if (!peopleFirst) Assert.True(state.ApplyPeople(request.Read.Generation, people));

        Assert.Equal(people, state.People);
        Assert.Equal(["1"], state.Cards.Ids());
        // The titles failing does not take the people away either.
        var retry = state.BeginSearch("x", SearchMediaFilter.All)!;
        if (peopleFirst) Assert.True(state.ApplyPeople(retry.Read.Generation, people));
        Assert.True(state.Fail(retry, new HttpRequestException()));
        if (!peopleFirst) Assert.True(state.ApplyPeople(retry.Read.Generation, people));
        Assert.Equal(people, state.People);
    }

    [Fact]
    public async Task ResetFailureKeepsExistingTitlesInsteadOfShowingEmptyFeedback()
    {
        using var state = new SearchResults();
        using var old = await PageAsync(true, "1");
        state.ApplyPage(state.BeginSearch("old", SearchMediaFilter.All)!, old);
        var reset = state.BeginSearch("new", SearchMediaFilter.All)!;
        state.Fail(reset, new HttpRequestException());

        Assert.Equal(["1"], state.Cards.Ids());
        Assert.Null(state.Feedback([SearchMediaFilter.All]));
        Assert.Equal("Couldn't update results", state.Status);
        Assert.Equal(SearchContentTarget.Titles, state.FirstContentTarget);
        // Those titles are of another query: they don't go on.
        Assert.Null(state.BeginMore(retry: true));
    }

    [Theory]
    [InlineData(false, false, false, SearchContentTarget.Filters)]
    [InlineData(false, false, true, SearchContentTarget.Retry)]
    [InlineData(false, true, true, SearchContentTarget.Titles)]
    [InlineData(true, false, true, SearchContentTarget.People)]
    [InlineData(true, true, true, SearchContentTarget.People)]
    public async Task FirstContentUsesOfficialFocusPrecedence(bool people, bool titles, bool error, SearchContentTarget expected)
    {
        using var state = new SearchResults();
        using var page = titles ? await PageAsync(false, "1") : await PageAsync(false);
        state.ApplyPage(state.BeginSearch("x", SearchMediaFilter.All)!, page);
        if (error) state.Fail(state.BeginSearch("x", SearchMediaFilter.All)!, new HttpRequestException());
        if (people) state.ApplyPeople(state.Generation, [new SearchPerson("7", "X", null)]);

        Assert.Equal(expected, state.FirstContentTarget);
    }

    [Fact]
    public async Task FailedPaginationKeepsCardsAndCursorAndRequiresExplicitRetry()
    {
        using var state = new SearchResults();
        using var one = await PageAsync(true, "1");
        state.ApplyPage(state.BeginSearch("x", SearchMediaFilter.All)!, one);
        var more = state.BeginMore()!;

        Assert.True(state.Fail(more, new HttpRequestException("https://secret.example/token")));
        Assert.Equal(["1"], state.Cards.Ids());
        Assert.True(state.HasMore);
        Assert.False(state.IsLoadingMore);
        Assert.Equal("Couldn't update results", state.Status);
        Assert.Equal("Unable to connect to the server.", state.Error);
        Assert.Null(state.BeginMore());
        AssertGoesOnAfter(one, state.BeginMore(retry: true));
        Assert.Null(state.Error);
    }

    [Fact]
    public async Task DuplicateOnlyPageCannotCauseAnAutomaticRetryStorm()
    {
        using var state = new SearchResults();
        using var one = await PageAsync(true, "1");
        state.ApplyPage(state.BeginSearch("x", SearchMediaFilter.All)!, one);

        using var same = await PageAsync(true, "1");
        state.ApplyPage(state.BeginMore()!, same);

        Assert.Equal(["1"], state.Cards.Ids());
        Assert.Equal("Couldn't load more", state.Error);
        Assert.Null(state.BeginMore());
    }

    [Theory]
    [InlineData(-1, 40, false)]
    [InlineData(33, 40, false)]
    [InlineData(34, 40, true)]
    [InlineData(39, 40, true)]
    [InlineData(0, 1, true)]
    [InlineData(0, 0, false)]
    public void PaginationStartsWithinSixVisibleItems(int lastVisible, int count, bool expected) =>
        Assert.Equal(expected, SearchResults.IsNearEnd(lastVisible, count));
}

public class SearchPresentationTests
{
    [Theory]
    [InlineData("", 7, true, "error", true, true, true, null)]
    [InlineData(" \t ", 7, false, null, false, false, false, null)]
    [InlineData("x", 0, true, "error", false, false, false, "Searching…")]
    [InlineData("x", 7, false, "error", false, false, false, "Couldn't update results")]
    [InlineData("x", 0, false, null, false, false, true, "No matching titles")]
    [InlineData("x", 0, false, null, false, true, false, "No results")]
    [InlineData("x", 1, false, null, false, false, false, "1 result")]
    [InlineData("x", 1, false, null, true, true, false, "1 result")]
    [InlineData("x", 1, false, null, false, true, false, "About 1 results")]
    [InlineData("x", 40, false, null, true, true, false, "40+ results")]
    [InlineData("x", 42, false, null, false, true, false, "About 42 results")]
    [InlineData("x", 42, false, null, false, false, false, "42 results")]
    public void StatusCopiesOfficialPrecedence(string query, long total, bool searching, string? error,
        bool partial, bool estimated, bool people, string? expected) =>
        Assert.Equal(expected, SearchText.Status(query, total, searching, error, partial, estimated, people));

    [Fact]
    public void AvailableFiltersUseLibraryCapabilitiesNotMusicAsAnAudiobookProxy()
    {
        IReadOnlyList<SearchMediaFilter> For(params string[] types) => SearchMediaFilter.FromTabs(
            LibraryTabs.From(types.Select(type => new UserLibrary { Type = type })));

        Assert.Equal([SearchMediaFilter.All], For());
        Assert.Equal([SearchMediaFilter.All], For("music", "audio", "ebook"));
        Assert.Equal([SearchMediaFilter.All, SearchMediaFilter.Movies, SearchMediaFilter.Series], For("movies"));
        Assert.Equal([SearchMediaFilter.All, SearchMediaFilter.Movies, SearchMediaFilter.Series], For("series"));
        Assert.Equal([SearchMediaFilter.All, SearchMediaFilter.Audiobooks], For(" AUDIOBOOKS "));
        Assert.Equal([SearchMediaFilter.All, SearchMediaFilter.Movies, SearchMediaFilter.Series, SearchMediaFilter.Audiobooks], For("mixed", "audiobook"));
    }

    [Fact]
    public void PromptsAndEmptyDescriptionsUseOfficialConjunctions()
    {
        Assert.Equal("Search your library", SearchText.Prompt([SearchMediaFilter.All]));
        Assert.Equal("Search audiobooks", SearchText.Prompt([SearchMediaFilter.All, SearchMediaFilter.Audiobooks]));
        Assert.Equal("Search movies and series", SearchText.Prompt([SearchMediaFilter.All, SearchMediaFilter.Movies, SearchMediaFilter.Series]));
        Assert.Equal("Find movies, series, and audiobooks in one place.", SearchText.Description(
            [SearchMediaFilter.All, SearchMediaFilter.Movies, SearchMediaFilter.Series, SearchMediaFilter.Audiobooks]));
    }

    [Fact]
    public void ErrorCopyUsesSafeProblemDetailsAndNeverRawNetworkExceptions()
    {
        Assert.Equal("Try later.", SearchText.ErrorMessage(new Problem { Detail = "Try later.", Title = "Unavailable" }));
        Assert.Equal("Unavailable", SearchText.ErrorMessage(new Problem { Title = "Unavailable" }));
        Assert.Equal("Unavailable", SearchText.ErrorMessage(new Problem { Detail = " \t ", Title = "Unavailable" }));
        Assert.Equal("Search failed", SearchText.ErrorMessage(new Problem { Detail = " \t ", Title = " \t " }));
        Assert.Equal("Unable to connect to the server.", SearchText.ErrorMessage(new HttpRequestException("https://secret.example/token")));
        Assert.Equal("The request timed out. Try again.", SearchText.ErrorMessage(new TaskCanceledException()));
        Assert.Equal("Search failed", SearchText.ErrorMessage(new Exception("internal stack trace")));
    }
}
