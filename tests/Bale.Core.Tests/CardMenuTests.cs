using System.Text.Json;
using Bale.Core.Browse;
using Bale.Core.Detail;
using static Bale.Core.Tests.TitleTestSupport;

namespace Bale.Core.Tests;

public class CardMenuTests
{
    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void DetailEpisodeHasOnlyWatchedAndFavorite(bool on)
    {
        var entries = CardMenu.ForEpisode(on, on);
        Assert.Equal([CardAction.Watched, CardAction.Favorite], entries.Select(entry => entry.Action));
        Assert.Equal(on ? "Mark as Unwatched" : "Mark as Watched", entries[0].Label);
        Assert.Equal(on ? "Remove from Favorites" : "Add to Favorites", entries[1].Label);
    }

    [Theory]
    [InlineData(CardAction.Watched, false, "POST", "watched")]
    [InlineData(CardAction.Watched, true, "DELETE", "watched")]
    [InlineData(CardAction.Favorite, false, "PUT", "favorites")]
    [InlineData(CardAction.Favorite, true, "DELETE", "favorites")]
    [InlineData(CardAction.Watchlist, false, "PUT", "watchlist")]
    [InlineData(CardAction.Watchlist, true, "DELETE", "watchlist")]
    public async Task TogglesReuseDetailEndpoints(CardAction action, bool before, string method, string endpoint)
    {
        using var server = InOrder((204, ""));
        using var client = GridFeedTests.SignedIn(server);
        var flags = new ItemFlags(before, before, before);
        var result = await CardMenu.ToggleAsync(client.Detail, "item", flags, action);
        Assert.Equal(CardMenu.Toggle(flags, action), result);
        Assert.Equal((method, $"/api/v2/{endpoint}/item"), (server.Requests.Single().Method, server.Requests.Single().Target));
    }

    [Fact]
    public async Task AnEpisodesWriteAlsoReadsItsSeriesAgain()
    {
        const string series = """{"content_id":"show","type":"series"}""";
        using var server = InOrder((200, series), (204, ""), (200, series));
        using var client = GridFeedTests.SignedIn(server);
        await client.Detail.GetAsync("show");
        await CardMenu.ToggleAsync(client.Detail, "episode", new(false, false, false), CardAction.Watched);
        await client.Detail.GetAsync("show");
        Assert.Equal(3, server.Requests.Length);
    }

    [Fact]
    public async Task FailedWritePropagatesWithoutChangingTheSnapshot()
    {
        using var server = InOrder((500, """{"title":"Write failed","status":500}"""));
        using var client = GridFeedTests.SignedIn(server);
        var flags = new ItemFlags(false, false, false);
        await Assert.ThrowsAnyAsync<ApiException>(() => CardMenu.ToggleAsync(client.Detail, "item", flags, CardAction.Watched));
        Assert.False(flags.Played);
        Assert.Throws<ArgumentOutOfRangeException>(() => CardMenu.Toggle(flags, CardAction.Play));
    }

    [Fact]
    public async Task EpisodeFavoriteReadsMembershipAndTreatsOnly404AsAbsent()
    {
        using var server = InOrder((200, """{"item_id":"e"}"""), (404, """{"status":404}"""), (500, """{"status":500}"""));
        using var client = GridFeedTests.SignedIn(server);
        Assert.True(await client.Detail.IsFavoriteAsync("e"));
        Assert.False(await client.Detail.IsFavoriteAsync("e"));
        await Assert.ThrowsAnyAsync<ApiException>(() => client.Detail.IsFavoriteAsync("e"));
    }
}
