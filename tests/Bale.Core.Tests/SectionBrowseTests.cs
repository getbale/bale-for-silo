using System.Net;
using System.Text.Json;
using Bale.Core.Api.Models;
using Bale.Core.Browse;

namespace Bale.Core.Tests;

public class SectionBrowseTests
{
    [Theory]
    [InlineData(null, "home")]
    [InlineData("12", "library")]
    public async Task SectionSourceUsesFiftyItemCursorPagesInItsOriginalScope(string? libraryId, string scope)
    {
        using var silo = new TestSilo(
            """{"items":[{"content_id":"1","type":"movie","title":"One"}],"total":51,"total_exact":true,"page":{"has_more":true,"next_cursor":"opaque +/=?&"}}""",
            """{"items":[{"content_id":"2","type":"movie","title":"Two"}],"total":51,"total_exact":true,"page":{"has_more":false}}""");
        ICatalogGridSource source = new SectionBrowseSource("recent", "Recently Added", libraryId);

        using var first = await source.LoadAsync(silo);
        using var last = await source.LoadAsync(silo, before: first);

        Assert.Equal("Recently Added", source.Title);
        Assert.Equal(libraryId, source.OpensIn);
        Assert.Equal("1", Assert.Single(first.Cards.Ids()));
        Assert.Equal("2", Assert.Single(last.Cards.Ids()));
        Assert.Equal(51, first.Total);
        Assert.True(first.TotalExact);
        Assert.Null(last.Next);
        var query = silo.Requests[0].Query;
        Assert.Equal("section", query["source"]);
        Assert.Equal("recent", query["section_id"]);
        Assert.Equal(scope, query["scope"]);
        Assert.Equal("50", query["limit"]);
        Assert.Equal("208", query["poster_width"]);
        Assert.Equal("372", query["still_width"]);
        Assert.Equal(libraryId, query.GetValueOrDefault("library_id"));
        Assert.DoesNotContain(new[] { "q", "person_id", "type", "sort", "order", "seek", "offset", "cursor" }, query.ContainsKey);
        Assert.Equal("opaque +/=?&", silo.Requests[1].Query["cursor"]);
    }

    /// <summary>"Recently Added in Movies 4K" on Home: the list is Home's, its titles open in that library.</summary>
    [Fact]
    public async Task ARowOfHomeAboutOneLibraryIsStillReadFromHome()
    {
        using var silo = new TestSilo("""{"items":[],"page":{"has_more":false}}""");
        ICatalogGridSource source = new SectionBrowseSource("recent", "Recently Added in Movies 4K") { OpensIn = "4" };
        using var page = await source.LoadAsync(silo);
        var query = silo.Requests[0].Query;
        Assert.Equal("home", query["scope"]);
        Assert.False(query.ContainsKey("library_id"));
        Assert.Equal("4", source.OpensIn);
    }

    [Fact]
    public async Task MixedLibraryScopeFiltersLocallyAndDrainsPagesThatHaveNoMatchingCards()
    {
        using var silo = new TestSilo(
            """{"items":[{"content_id":"s","type":"series"},{"content_id":"b","type":"ebook"}],"page":{"has_more":true,"next_cursor":"next"}}""",
            """{"items":[{"content_id":"m","type":"movie"}],"page":{"has_more":false}}""");
        var source = new SectionBrowseSource("mixed", "New", "12", "movie");

        using var page = await source.LoadAsync(silo);

        Assert.Equal("m", Assert.Single(page.Cards.Ids()));
        Assert.Null(page.Next);
        Assert.Equal(2, silo.Requests.Length);
        Assert.Equal("next", silo.Requests[1].Query["cursor"]);
        Assert.All(silo.Requests, request => Assert.False(request.Query.ContainsKey("type")));
    }

    [Theory]
    [InlineData("movie", "movie", true)]
    [InlineData("movie", " Movies ", true)]
    [InlineData("movie", "film", true)]
    [InlineData("movie", "episode", false)]
    [InlineData("series", "series", true)]
    [InlineData("series", "show", true)]
    [InlineData("series", " SHOWS ", true)]
    [InlineData("series", "tv", true)]
    [InlineData("series", "episode", true)]
    [InlineData("series", "movie", false)]
    [InlineData(null, "audiobook", true)]
    public async Task MediaScopeMatchesTheOfficialLibraryAliases(string? scope, string type, bool expected)
    {
        using var silo = new TestSilo(JsonSerializer.Serialize(new { items = new[] { new { content_id = "1", type } } }));

        using var page = await new SectionBrowseSource("row", "Row", MediaScope: scope).LoadAsync(silo);

        Assert.Equal(expected ? ["1"] : [], page.Cards.Ids());
    }

    [Fact]
    public async Task SectionGridsKeepAudiobooksButHideReadingMedia()
    {
        using var silo = new TestSilo("""{"items":[{"content_id":"a","type":"audiobook"},{"content_id":"m","type":"movie"},{"content_id":"e","type":"ebook"},{"content_id":"c","type":"comic"},{"content_id":"g","type":"manga"}],"page":{"has_more":false}}""");

        using var page = await new SectionBrowseSource("row", "Row").LoadAsync(silo);

        Assert.Equal(["a", "m"], page.Cards.Ids());
    }

    [Theory]
    [InlineData("")]
    [InlineData(" ")]
    public async Task BlankSectionIsRejectedBeforeTransport(string id)
    {
        using var silo = new TestSilo();

        await Assert.ThrowsAnyAsync<ArgumentException>(() => new SectionBrowseSource(id, "Row").LoadAsync(silo));
        Assert.Empty(silo.Requests);
    }

    [Theory]
    [InlineData("0")]
    [InlineData("-1")]
    [InlineData("")]
    [InlineData("not-a-library")]
    public async Task InvalidLibraryScopeCannotAccidentallyReadHome(string libraryId)
    {
        using var silo = new TestSilo();

        await Assert.ThrowsAsync<ArgumentException>(() => new SectionBrowseSource("row", "Row", libraryId).LoadAsync(silo));
        Assert.Empty(silo.Requests);
    }

    [Fact]
    public async Task HiddenOnlyPagesCannotLoopTheirContinuation()
    {
        using var silo = new TestSilo("""{"items":[{"content_id":"b","type":"ebook"}],"page":{"has_more":true,"next_cursor":"again"}}""",
            """{"items":[{"content_id":"c","type":"comic"}],"page":{"has_more":true,"next_cursor":"again"}}""");

        await Assert.ThrowsAsync<InvalidDataException>(() => new SectionBrowseSource("row", "Row").LoadAsync(silo));
        Assert.Equal(2, silo.Requests.Length);
    }

    [Fact]
    public async Task RemovedSectionKeepsItsNotFoundStatusForThePage()
    {
        using var silo = new TestSilo().Enqueue("""{"title":"Not Found","status":404}""", HttpStatusCode.NotFound);

        var error = await Assert.ThrowsAsync<Problem>(() => new SectionBrowseSource("removed", "Removed").LoadAsync(silo));

        Assert.Equal(404, error.ResponseStatusCode);
    }

    [Fact]
    public async Task CanceledSourceDoesNotSendARequest()
    {
        using var silo = new TestSilo();
        using var cancellation = new CancellationTokenSource();
        cancellation.Cancel();

        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => new SectionBrowseSource("row", "Row").LoadAsync(silo, cancellationToken: cancellation.Token));
        Assert.Empty(silo.Requests);
    }
}
