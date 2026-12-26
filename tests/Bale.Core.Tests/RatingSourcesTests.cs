using System.Net;
using Bale.Core.Connection;

namespace Bale.Core.Tests;

/// <summary>RatingSourcesStore.kt: the rating sources a server shows, which decide the rating sorts a list offers.</summary>
public class RatingSourcesTests
{
    [Fact]
    public async Task TheProbeSaysWhichSourcesAreShown()
    {
        using var silo = new TestSilo(
            """{"allowed":true,"state":"available","revision":"1","sources":[{"source":"imdb","name":"IMDb"},{"source":"rt_critic","name":"RT"}]}""");
        var ratings = silo.Client.LibraryBrowse.RatingSources;
        Assert.Empty(ratings.Shown);
        var shown = await ratings.RefreshAsync();
        Assert.Equal("/api/v2/capabilities/ratings", silo.Requests[0].Target);
        Assert.Equal(["imdb", "rt_critic"], shown.Order(StringComparer.Ordinal));
        Assert.Equal(shown, ratings.Shown);
    }

    [Theory]
    [InlineData("disabled")]
    [InlineData("not_configured")]
    [InlineData("unsupported")]
    public async Task UnavailableCapabilityShowsNoRatingSources(string state)
    {
        using var silo = new TestSilo($$"""{"allowed":true,"state":"{{state}}","revision":"1","sources":[{"source":"rt_critic"}]}""");
        Assert.Empty(await silo.Client.LibraryBrowse.RatingSources.RefreshAsync());
    }

    [Fact]
    public async Task FailedProbeKeepsThePreviousAnswerAndProfileSwitchClearsIt()
    {
        using var silo = new TestSilo("""{"allowed":true,"state":"available","revision":"1","sources":[{"source":"rt_audience"}]}""")
            .Enqueue("""{"title":"Broken"}""", HttpStatusCode.InternalServerError);
        var ratings = silo.Client.LibraryBrowse.RatingSources;
        await ratings.RefreshAsync();
        await Assert.ThrowsAnyAsync<Exception>(() => ratings.RefreshAsync());
        Assert.Contains("rt_audience", ratings.Shown);
        silo.Client.UseProfile("2");
        Assert.Empty(ratings.Shown);
    }

    [Fact]
    public async Task AnswerArrivingAfterAResetIsDropped()
    {
        var (asked, answer) = (new TaskCompletionSource(), new TaskCompletionSource());
        using var server = new LoopbackApiServer(_ => (200, """{"allowed":true,"state":"available","revision":"1","sources":[{"source":"rt_critic"}]}"""))
        {
            Wait = _ =>
            {
                asked.SetResult();
                return answer.Task;
            },
        };
        using var client = new SiloClient(server.Uri, new ClientIdentity("d", "Test Xbox", "xbox", "Bale"));
        var ratings = client.LibraryBrowse.RatingSources;
        var probe = ratings.RefreshAsync();
        await asked.Task;
        ratings.Reset();
        answer.SetResult();
        await probe;
        Assert.Empty(ratings.Shown);
    }
}
