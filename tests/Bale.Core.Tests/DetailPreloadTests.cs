namespace Bale.Core.Tests;

/// <summary>A title that a landing reads while focus rests on its card.</summary>
public sealed class DetailPreloadTests
{
    /// <summary>What the page then opens with: an episode's page becomes its series' page, so both are here.</summary>
    [Theory]
    [InlineData("movie", new[] { "movie" })]
    [InlineData("episode", new[] { "episode", "series" })]
    public async Task ThePageOpensWithoutAnotherRead(string card, string[] read)
    {
        using var server = Server();
        using var client = GridFeedTests.SignedIn(server);

        await client.Detail.PreloadPageAsync(card);
        Assert.Equal(read, server.Requests.Select(Title));

        foreach (var title in read) Assert.Equal(title, (await client.Detail.GetAsync(title)).ContentId);
        Assert.Equal(read.Length, server.Requests.Length);
    }

    [Fact]
    public async Task AFailedReadIsLeftToThePage()
    {
        using var server = Server();
        using var client = GridFeedTests.SignedIn(server);

        await client.Detail.PreloadPageAsync("gone");
        await Assert.ThrowsAnyAsync<Exception>(() => client.Detail.GetAsync("gone"));

        Assert.Equal(["gone", "gone"], server.Requests.Select(Title));
    }

    private static LoopbackApiServer Server() => new(request => Title(request) switch
    {
        "movie" => (200, """{"content_id":"movie","type":"movie"}"""),
        "episode" => (200, """{"content_id":"episode","type":"episode","series_id":"series","season_number":2}"""),
        "series" => (200, """{"content_id":"series","type":"series"}"""),
        _ => (404, "{}"),
    });

    private static string Title(LoopbackApiRequest request) => request.Path.Split('/')[^1];
}
