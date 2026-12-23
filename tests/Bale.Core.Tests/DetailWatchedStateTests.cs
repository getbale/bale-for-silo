using System.Collections.Concurrent;
using Bale.Core.Browse;
using Bale.Core.Detail;
using Microsoft.Kiota.Abstractions;

namespace Bale.Core.Tests;

public class DetailWatchedStateTests
{
    [Fact]
    public async Task AWatchedMovieLosesResumeAndStartOverAndKeepsEverythingElse()
    {
        using var server = new Server
        {
            ["items/m"] = """
                {"content_id":"m","type":"movie","title":"Shown","versions":[{"file_id":"f1"},{"file_id":"f2"}],
                "user_data":{"position_seconds":600,"duration_seconds":6000,"last_file_id":"f1"}}
                """,
        };
        var feed = server.Feed;
        var shown = await feed.GetAsync("m");
        Assert.Equal(new[] { "play", "restart", "watchlist", "more" }, Buttons(shown));

        server["items/m"] = """
            {"content_id":"m","type":"movie","title":"Read","user_data":{"last_file_id":"f2"},"user_state":{"played":true}}
            """;
        feed.Forget("m");
        var state = await DetailWatchedState.ReadAsync(feed, shown, playing: null, loaded: Array.Empty<long>());
        Assert.Equal(new[] { "items/m", "items/m" }, server.Asked);

        // Added to the watchlist while the read ran.
        shown = shown with { Flags = shown.Flags with { InWatchlist = true } };
        var after = shown.WithWatchedState(state.Title);
        Assert.Equal(new ItemFlags(true, false, true), after.Flags);
        Assert.Equal(new[] { "play", "watchlist", "more" }, Buttons(after));
        Assert.Null(after.PlaybackPositionSeconds);
        Assert.Equal(("f2", "Shown", 2), (after.LastFileId, after.Title, after.Versions.Count));
        // Marked unwatched again meanwhile: that write owns the flag until its answer is here.
        Assert.False(shown.WithWatchedState(state.Title, keepPlayed: true).Flags.Played);
    }

    [Fact]
    public async Task AWatchedSeriesBringsItsCountsItsEpisodesAndPlaysPosition()
    {
        using var server = new Server
        {
            ["items/show"] = """{"content_id":"show","type":"series"}""",
            ["items/e2"] = """{"content_id":"e2","type":"episode","series_id":"show","user_data":{"position_seconds":0}}""",
            ["series/show/seasons"] = """
                {"items":[{"content_id":"s3","season_number":3,"episode_count":1},
                {"content_id":"s2","season_number":2,"episode_count":1,"user_data":{"watched_count":1,"played":true}},
                {"content_id":"s1","season_number":1,"episode_count":2,"user_data":{"watched_count":2,"played":true}}]}
                """,
            ["series/show/seasons/1/episodes"] = """
                {"items":[{"content_id":"e1","episode_number":1,"user_data":{"played":true}},
                {"content_id":"e2","episode_number":2,"user_data":{"played":true}}]}
                """,
        };
        var feed = server.Feed;
        var state = await DetailWatchedState.ReadAsync(feed, await feed.GetAsync("show"), "e2", new long[] { 1 });
        Assert.Equal(0, state.Playing?.PlaybackPositionSeconds);
        Assert.All(Assert.Single(state.Episodes).Value, episode => Assert.True(episode.Played));

        // The page's seasons stay where they are, also one the answer doesn't name; a new one waits for the next visit.
        var seasons = state.SeasonsFor(new SeasonChoice[] { new(0, "Specials", 1), new(1, "Season 1", 2), new(2, "Season 2", 1) });
        Assert.Equal(new long[] { 0, 1, 2 }, seasons.Select(season => season.Number));
        Assert.Equal(new[] { false, true, true }, seasons.Select(season => season.Played));
        Assert.Equal(new[] { "", "2 episodes", "1 episode" }, seasons.Select(season => season.Tab.Count));
    }

    [Theory]
    [InlineData("items/show")]
    [InlineData("items/e2")]
    [InlineData("series/show/seasons")]
    [InlineData("series/show/seasons/1/episodes")]
    public async Task APartThatCannotBeReadFailsTheWholeRead(string missing)
    {
        using var server = new Server
        {
            ["items/show"] = """{"content_id":"show","type":"series"}""",
            ["items/e2"] = """{"content_id":"e2","type":"episode"}""",
            ["series/show/seasons"] = """{"items":[]}""",
            ["series/show/seasons/1/episodes"] = """{"items":[]}""",
        };
        var feed = server.Feed;
        var series = await feed.GetAsync("show");
        feed.ForgetAll();
        server.Remove(missing);
        await Assert.ThrowsAnyAsync<ApiException>(() => DetailWatchedState.ReadAsync(feed, series, "e2", new long[] { 1 }));
    }

    [Fact]
    public async Task AFailedReReadNamesWhatIsStillOld()
    {
        using var server = new Server
        {
            ["items/show"] = """{"content_id":"show","type":"series"}""",
            ["items/m"] = """{"content_id":"m","type":"movie"}""",
        };
        var feed = server.Feed;
        Assert.Equal("Updated, but couldn't refresh episodes. Try again.", DetailWatchedState.FailedMessage(await feed.GetAsync("show")));
        Assert.Equal("Updated, but couldn't refresh this title. Try again.", DetailWatchedState.FailedMessage(await feed.GetAsync("m")));
    }

    private static IEnumerable<string> Buttons(ItemDetail detail) =>
        RustDetailItems.Actions(detail, hasTrailer: false).Select(action => action.Kind);

    /// <summary>Answers catalog reads by path, in any order; a path without an answer fails.</summary>
    private sealed class Server : IDisposable
    {
        private readonly ConcurrentDictionary<string, string> _answers = new();
        private readonly LoopbackApiServer _server;
        private readonly SiloClient _client;

        public Server()
        {
            _server = new(request => _answers.TryGetValue(Path(request), out var json) ? (200, json) : (500, "{}"));
            _client = GridFeedTests.SignedIn(_server);
        }

        public DetailFeed Feed => _client.Detail;

        public IEnumerable<string> Asked => _server.Requests.Select(Path);

        public string this[string path] { set => _answers[path] = value; }

        public void Remove(string path) => _answers.TryRemove(path, out _);

        public void Dispose()
        {
            _client.Dispose();
            _server.Dispose();
        }

        private static string Path(LoopbackApiRequest request) => request.Path.Replace("/api/v2/catalog/", string.Empty);
    }
}
