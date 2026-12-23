using System.Text.Json;
using Bale.Core.Browse;

namespace Bale.Core.Tests;

public sealed class CatalogGridTests : IDisposable
{
    private readonly TestGridPages _pages = new();

    public void Dispose() => _pages.Dispose();

    private static MediaCard Card(string id, string type = "movie") =>
        new(id, type, id, null, null, null, null, null, null, null, null, null, null, [], null, null, null);

    private Task<GridPageResult> PageAsync(bool more, params string[] titles) => _pages.PageAsync(titles, more ? "next" : null);

    private static void AssertGoesOnAfter(GridPageResult page, GridRequest? request) =>
        Assert.True(JsonElement.DeepEquals(page.Next!.Next, request!.After!.Next));

    [Theory]
    [InlineData(false, 1, true, true)]
    [InlineData(false, 20, true, true)]
    [InlineData(true, 1, true, false)]
    [InlineData(false, 0, true, false)]
    [InlineData(false, 1, false, false)]
    public void EveryNonemptyNonfeaturedSectionOffersExploreEvenWhenShort(bool featured, int count, bool section, bool expected)
    {
        var row = new MediaRow("row", "Row", "recent", featured, CardShape.Poster,
            Enumerable.Range(1, count).Select(id => Card(id.ToString())).ToList())
        {
            ExploreSource = section ? new SectionBrowseSource("row", "Row") : null,
        };

        Assert.Equal(expected, row.OffersExploreAll);
    }

    // tvOS SectionRow.swift showsWholeSection (owner 2026-12-04).
    [Theory]
    [InlineData("continue_watching", 1, 1, 0, false)] // whole list: the page would repeat it
    [InlineData("next_up", 3, 3, 10, true)]             // tvOS: Next Up always keeps it
    [InlineData("in_progress", 2, 0, 0, true)]          // no total_count proves nothing
    [InlineData("continue_watching", 2, 5, 0, true)]    // more than it shows
    [InlineData("continue_watching", 20, 20, 0, true)]  // filled to the cap: cut there
    [InlineData("next_up", 10, 10, 10, true)]           // filled to its item_limit
    [InlineData("recent", 1, 1, 0, true)]               // only playback rows count their own list
    public void APlaybackRowThatShowsItsWholeListOffersNoExploreAll(string type, int cards, long total, long limit, bool expected)
    {
        var row = new MediaRow("row", "Row", type, false, CardShape.Landscape,
            Enumerable.Range(1, cards).Select(id => Card(id.ToString())).ToList())
        {
            ExploreSource = new SectionBrowseSource("row", "Row"),
            TotalCount = total,
            ItemLimit = limit,
        };

        Assert.Equal(expected, row.OffersExploreAll);
    }

    [Theory]
    [InlineData("for_you", "Anything", true)]
    [InlineData("FORYOU", "Anything", true)]
    [InlineData("recommendations", "Anything", true)]
    [InlineData("custom", "For You", true)]
    [InlineData("custom", "RECOMMENDED FOR YOU", true)]
    [InlineData("recent", "Recently Added", false)]
    public void SeeAllIsOnlyTheHomeForYouShortcut(string type, string title, bool expected)
    {
        var row = new MediaRow("row", title, type, false, CardShape.Poster, [Card("1")])
        {
            ExploreSource = new SectionBrowseSource("row", title),
        };

        Assert.Equal(expected, row.OffersSeeAll);
        Assert.False((row with { ExploreSource = new SectionBrowseSource("row", title, "12") }).OffersSeeAll);
        Assert.False((row with { ExploreSource = null }).OffersSeeAll);
    }

    [Theory]
    [InlineData("audiobook", 1)]
    [InlineData(" Audiobooks ", 1)]
    [InlineData("movie", 2d / 3)]
    [InlineData("series", 2d / 3)]
    [InlineData("episode", 2d / 3)]
    public void ArtworkKeepsSquareAudiobookCovers(string type, double expected) =>
        Assert.Equal(expected, Card("1", type).PosterAspectRatio);

    [Fact]
    public async Task PagesDeduplicateInOrderWithoutReplacingExistingCards()
    {
        using var state = new CatalogGridResults();
        var first = state.Begin();
        Assert.True(state.IsLoading);
        Assert.False(state.HasLoaded);
        Assert.False(first.Append);
        Assert.Null(first.After);
        Assert.Null(state.BeginMore());
        using var one = await PageAsync(true, "1", "1", "2");
        Assert.True(state.Apply(first, one));
        // Marks the card, so that another one of the same title would show.
        state.SetFlags(new("2", InWatchlist: true, Favorite: false, Played: false, ClearProgress: false));
        var more = state.BeginMore()!;
        Assert.True(more.Append);
        AssertGoesOnAfter(one, more);
        Assert.Null(state.BeginMore());

        using var two = await PageAsync(false, "2", "3");
        Assert.True(state.Apply(more, two));

        Assert.Equal(["1", "2", "3"], state.Cards.Ids());
        Assert.True(state.Cards!.Card(1)!.InWatchlist);
        Assert.True(state.HasLoaded);
        Assert.False(state.IsLoading);
        Assert.False(state.HasMore);
        Assert.Null(state.BeginMore());
        Assert.Null(state.Error);
        Assert.Null(state.LoadMoreError);
    }

    [Fact]
    public async Task InitialFailureAndRetryDoNotBecomeAPagingError()
    {
        using var state = new CatalogGridResults();

        Assert.True(state.Fail(state.Begin()));

        Assert.Equal("Couldn't load this row.", state.Error);
        Assert.Null(state.LoadMoreError);
        Assert.False(state.HasLoaded);
        Assert.False(state.IsLoading);
        Assert.Null(state.BeginMore(retry: true));
        var retry = state.Begin();
        Assert.Null(state.Error);
        Assert.True(state.IsLoading);
        using var page = await PageAsync(false);
        Assert.True(state.Apply(retry, page));
        Assert.True(state.HasLoaded);
        Assert.Equal(0, state.Count);
        Assert.Null(state.Error);
    }

    [Fact]
    public async Task InitialFailureRetainsSourceCopyUntilRetryAndRejectsStaleFailures()
    {
        using var state = new CatalogGridResults();
        var failed = state.Begin();

        Assert.True(state.Fail(failed, errorMessage: "Network error: Offline"));

        Assert.Equal("Network error: Offline", state.Error);
        Assert.Null(state.LoadMoreError);
        Assert.False(state.IsLoading);
        var retry = state.Begin();
        Assert.Null(state.Error);
        Assert.False(state.Fail(failed, errorMessage: "Stale server message"));
        Assert.Null(state.Error);
        Assert.True(state.IsLoading);
        using var page = await PageAsync(false);
        Assert.True(state.Apply(retry, page));
        Assert.Null(state.Error);
    }

    [Fact]
    public async Task FailedAppendKeepsCardsAndCursorAndRequiresExplicitRetry()
    {
        using var state = new CatalogGridResults();
        using var one = await PageAsync(true, "1");
        state.Apply(state.Begin(), one);
        var more = state.BeginMore()!;

        Assert.True(state.Fail(more, errorMessage: "Initial-page copy does not replace paging feedback"));

        Assert.Equal(["1"], state.Cards.Ids());
        Assert.Null(state.Error);
        Assert.Equal("Couldn't load more", state.LoadMoreError);
        Assert.True(state.HasMore);
        Assert.False(state.IsLoading);
        Assert.Null(state.BeginMore());
        var retry = state.BeginMore(retry: true)!;
        AssertGoesOnAfter(one, retry);
        Assert.Null(state.LoadMoreError);
        using var two = await PageAsync(false, "2");
        Assert.True(state.Apply(retry, two));
        Assert.Equal(["1", "2"], state.Cards.Ids());
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public async Task DuplicateOnlyPagesPauseAutomaticPagingOnlyWhenMorePagesRemain(bool hasMore)
    {
        using var state = new CatalogGridResults();
        using var one = await PageAsync(true, "1");
        state.Apply(state.Begin(), one);

        using var same = await PageAsync(hasMore, "1");
        state.Apply(state.BeginMore()!, same);

        Assert.Equal(1, state.Count);
        Assert.Null(state.Error);
        Assert.Null(state.BeginMore());
        Assert.Equal(hasMore, state.LoadMoreError is not null);
        Assert.Equal(hasMore, state.BeginMore(retry: true) is not null);
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task NotFoundMarksTheSectionUnavailableRatherThanRetryable(bool append)
    {
        using var state = new CatalogGridResults();
        var request = state.Begin();
        if (append)
        {
            using var one = await PageAsync(true, "1");
            state.Apply(request, one);
            request = state.BeginMore()!;
        }

        Assert.True(state.Fail(request, notFound: true));

        Assert.True(state.Unavailable);
        Assert.False(state.HasMore);
        Assert.False(state.IsLoading);
        Assert.Null(state.Error);
        Assert.Null(state.LoadMoreError);
        Assert.Null(state.BeginMore(retry: true));
        state.Begin();
        Assert.False(state.Unavailable);
        Assert.Equal(0, state.Count);
    }

    [Fact]
    public async Task ReloadClearsCardsAndRejectsThePreviousQueriesSuccessAndFailure()
    {
        using var state = new CatalogGridResults();
        using var before = await PageAsync(true, "old");
        state.Apply(state.Begin(), before);
        var old = state.BeginMore()!;

        var current = state.Begin();

        Assert.Null(state.Cards);
        Assert.Equal(0, state.Count);
        Assert.False(state.HasMore);
        Assert.True(state.IsLoading);
        Assert.False(state.HasLoaded);
        using var stale = await PageAsync(false, "stale");
        Assert.False(state.Apply(old, stale));
        Assert.False(state.Fail(old, notFound: true));
        Assert.True(state.IsLoading);
        Assert.False(state.Unavailable);
        using var page = await PageAsync(false, "current");
        Assert.True(state.Apply(current, page));
        Assert.Equal(["current"], state.Cards.Ids());
    }

    [Fact]
    public async Task LeavingRetainsPagesForBackButFencesInFlightRequests()
    {
        using var state = new CatalogGridResults();
        using var one = await PageAsync(true, "1");
        state.Apply(state.Begin(), one);
        var cards = state.Cards;
        var interrupted = state.BeginMore()!;

        state.StopLoading();

        Assert.True(state.HasLoaded);
        Assert.True(state.HasMore);
        Assert.False(state.IsLoading);
        Assert.Same(cards, state.Cards);
        Assert.Equal(["1"], cards.Ids());
        using var stale = await PageAsync(false, "stale");
        Assert.False(state.Apply(interrupted, stale));
        Assert.False(state.Fail(interrupted));
        var resumed = state.BeginMore()!;
        AssertGoesOnAfter(one, resumed);
        using var two = await PageAsync(false, "2");
        Assert.True(state.Apply(resumed, two));
        Assert.Equal(["1", "2"], state.Cards.Ids());
    }

    [Theory]
    [InlineData("2", 0, 1)]
    [InlineData("gone", 1, 1)]
    [InlineData("gone", 9, 2)]
    [InlineData("gone", -1, 0)]
    [InlineData(null, 1, 1)]
    public async Task FocusComesBackToTheTitleElseToThePlaceItHad(string? title, int index, int expected)
    {
        using var page = await PageAsync(false, "1", "2", "3");
        using var none = await PageAsync(false);

        Assert.Equal(expected, page.Cards!.ReturnIndex(title, index));
        Assert.Equal(-1, none.Cards!.ReturnIndex(title, index));
    }

    [Fact]
    public async Task MediaActionsUpdateTheRetainedCardWithoutChangingPagingOrAddingUnknownCards()
    {
        using var state = new CatalogGridResults();
        using var one = await PageAsync(true, "1", "2");
        state.Apply(state.Begin(), one);

        state.SetFlags(new("1", InWatchlist: false, Favorite: false, Played: true, ClearProgress: true));
        state.SetFlags(new("unknown", InWatchlist: true, Favorite: true, Played: true, ClearProgress: true));

        Assert.True(state.Cards!.Card(0)!.Played);
        Assert.False(state.Cards.Card(1)!.Played);
        Assert.Equal(["1", "2"], state.Cards.Ids());
        Assert.True(state.HasMore);

        state.RestoreFlags("unknown");
        state.RestoreFlags("1");

        Assert.False(state.Cards!.Card(0)!.Played);
        AssertGoesOnAfter(one, state.BeginMore());
    }

    [Fact]
    public async Task ADisposedListTakesNoAnswerAndHasNoCards()
    {
        var state = new CatalogGridResults();
        using var one = await PageAsync(true, "1");
        state.Apply(state.Begin(), one);
        var late = state.BeginMore()!;

        state.Dispose();

        Assert.False(state.Apply(late, one));
        Assert.False(state.Fail(late));
        state.StopLoading();
        state.SetFlags(new("1", true, true, true, true));
        Assert.Null(state.BeginMore(retry: true));
        Assert.Null(state.Cards);
        Assert.Equal((0, false, false), (state.Count, state.IsLoading, state.HasMore));
    }
}
