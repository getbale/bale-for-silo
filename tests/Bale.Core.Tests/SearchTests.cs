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
}
