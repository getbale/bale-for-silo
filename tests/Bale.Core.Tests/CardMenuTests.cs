using System.Net;
using System.Text.Json;
using Bale.Core.Browse;
using Bale.Core.Connection;
using Bale.Core.Detail;
using Bale.Core.People;
using Microsoft.Kiota.Abstractions;

namespace Bale.Core.Tests;

public class CardMenuTests
{
    private static readonly DateTimeOffset Stamp = DateTimeOffset.Parse("2026-10-01T12:00:00Z");

    private static MediaCard Card(string id = "movie", string type = "movie", string? series = null) =>
        new(id, type, "Title", null, null, null, null, null, null, null, null, null, series, [], null, null, null);

    [Fact]
    public void CatalogMenuMatchesOfficialOrderLabelsAndIcons()
    {
        Assert.Equal(
        [
            new(CardAction.Watched, "Mark as Watched", CardMenuIcon.Check),
            new(CardAction.Favorite, "Add to Favorites", CardMenuIcon.FavoriteBorder),
            new(CardAction.Watchlist, "Add to Watchlist", CardMenuIcon.BookmarkAdd),
        ], CardMenu.ForCard(Card()));
        Assert.Equal(
        [
            new(CardAction.Watched, "Mark as Unwatched", CardMenuIcon.VisibilityOff),
            new(CardAction.Favorite, "Remove from Favorites", CardMenuIcon.Favorite),
            new(CardAction.Watchlist, "Remove from Watchlist", CardMenuIcon.BookmarkRemove),
        ], CardMenu.ForCard(Card() with { Flags = new(true, true, true) }));
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void LandingTitleCardsHaveDetailsEvenWithoutASynopsis(bool home)
    {
        var entry = new CardMenuEntry(CardAction.Details, "Details", CardMenuIcon.Info);
        Assert.Contains(entry, CardMenu.ForCard(Card(), home: home, landing: true));
        Assert.DoesNotContain(entry, CardMenu.ForCard(Card(), home: home));
        Assert.DoesNotContain(entry, CardMenu.ForEpisode(played: false, favorite: false));
        var collection = Card() with { Collection = new("collection", false, null, null) };
        Assert.DoesNotContain(entry, CardMenu.ForCard(collection, home: home, landing: true));
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void DetailEpisodeHasOnlyWatchedAndFavorite(bool on)
    {
        var entries = CardMenu.ForEpisode(on, on);
        Assert.Equal([CardAction.Watched, CardAction.Favorite], entries.Select(entry => entry.Action));
        Assert.Equal(on ? "Mark as Unwatched" : "Mark as Watched", entries[0].Label);
        Assert.Equal(on ? CardMenuIcon.VisibilityOff : CardMenuIcon.Check, entries[0].Icon);
        Assert.Equal(on ? CardMenuIcon.Favorite : CardMenuIcon.FavoriteBorder, entries[1].Icon);
    }

    [Theory]
    [InlineData(null, "Play")]
    [InlineData(0d, "Resume")]
    [InlineData(60d, "Resume")]
    public void OnlyContinueWatchingPrependsPlayOrResume(double? position, string label)
    {
        var card = Card("episode", "episode", "show") with { PositionSeconds = position, ProgressUpdatedAt = Stamp };
        var menu = CardMenu.ForCard(card, home: true, sectionType: "continue_watching");
        Assert.Equal([CardAction.Play, CardAction.Watched, CardAction.Favorite, CardAction.Watchlist, CardAction.RemoveFromHome],
            menu.Select(entry => entry.Action));
        Assert.Equal(new(CardAction.Play, label, CardMenuIcon.Play), menu[0]);
        Assert.Equal(new(CardAction.RemoveFromHome, "Remove from Continue Watching", CardMenuIcon.Close), menu[^1]);
        Assert.DoesNotContain(CardMenu.ForCard(card, home: true, sectionType: "next_up"), entry => entry.Action == CardAction.Play);
        Assert.DoesNotContain(CardMenu.ForCard(card, sectionType: "continue_watching"), entry => entry.Action == CardAction.Play);
    }

    [Fact]
    public void PlayStartsTheServersResumeTargetOrTheCardItself()
    {
        // A series card resumes the episode the server names (play_content_id); a card that plays itself has none.
        Assert.Equal("e7", CardMenu.PlayTarget(Card("show", "series") with { PlayContentId = "e7" }));
        Assert.Equal("show", CardMenu.PlayTarget(Card("show", "series") with { PlayContentId = null }));
        Assert.Equal("movie", CardMenu.PlayTarget(Card() with { PlayContentId = " " }));
    }

    [Fact]
    public void RemovalIsHomeProgressOnlyAndNeedsAnAnchor()
    {
        var next = Card("episode", "episode", "show");
        var entries = CardMenu.ForCard(next, home: true, sectionType: "next_up");
        Assert.Equal([CardAction.Watched, CardAction.Favorite, CardAction.Watchlist, CardAction.RemoveFromHome], entries.Select(entry => entry.Action));
        Assert.Equal("Remove from Next Up", entries[^1].Label);
        Assert.DoesNotContain(CardMenu.ForCard(next, home: true, sectionType: "recently_added"), entry => entry.Action == CardAction.RemoveFromHome);
        Assert.DoesNotContain(CardMenu.ForCard(next, sectionType: "next_up"), entry => entry.Action == CardAction.RemoveFromHome);
        Assert.DoesNotContain(CardMenu.ForCard(Card(), home: true, sectionType: "next_up"), entry => entry.Action == CardAction.RemoveFromHome);
        Assert.Null(HomeCardDismissal.For(Card() with { SeriesId = " " }));
        Assert.Equal("continue_watching", HomeCardDismissal.For(next with { ProgressUpdatedAt = Stamp })!.Surface);
    }

    [Theory]
    [InlineData("continue_watching", true, true)]
    [InlineData("IN_PROGRESS", true, true)]
    [InlineData("next_up", false, true)]
    [InlineData("custom_up_next", false, true)]
    [InlineData("recently_added", false, false)]
    public void SectionDetectionMatchesSkylineFeed(string section, bool play, bool progress)
    {
        Assert.Equal(play, CardMenu.IsContinueWatching(section));
        Assert.Equal(progress, CardMenu.IsProgressRow(section));
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void EitherWatchedDirectionClearsCardAndEpisodeResume(bool played)
    {
        var card = (Card() with { PositionSeconds = 80, Progress = 0.5, RemainingMinutes = 20, Flags = new(true, true, !played) }).WithPlayed(played);
        Assert.Equal(new(true, true, played), card.Flags);
        Assert.Equal(0, card.PositionSeconds);
        Assert.Null(card.Progress);
        Assert.Null(card.RemainingMinutes);
        var episode = new EpisodeCard("e", 1, 2, "Title", null, null, null, 40, 0.5, !played)
        {
            ResumeSeconds = 80,
            IsInProgress = true,
        }.WithPlayed(played);
        Assert.Equal(played, episode.Played);
        Assert.Null(episode.Progress);
        Assert.Null(episode.ResumeSeconds);
        Assert.False(episode.IsInProgress);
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
        var handler = new StubHandler().Enqueue(HttpStatusCode.NoContent, "");
        var (browse, detail) = Feeds(handler);
        var flags = new ItemFlags(before, before, before);
        var result = await CardMenu.ToggleAsync(detail, "item", flags, action);
        Assert.Equal(CardMenu.Toggle(flags, action), result);
        Assert.Equal(method, handler.Requests.Single().Method.Method);
        Assert.Equal($"/api/v2/{endpoint}/item", handler.Requests.Single().RequestUri!.AbsolutePath);
    }

    [Fact]
    public async Task AnEpisodesWriteAlsoReadsItsSeriesAgain()
    {
        const string series = """{"content_id":"show","type":"series"}""";
        var handler = new StubHandler().Enqueue(series).Enqueue(HttpStatusCode.NoContent, "").Enqueue(series);
        var (_, detail) = Feeds(handler);
        await detail.GetAsync("show");
        await CardMenu.ToggleAsync(detail, "episode", new(false, false, false), CardAction.Watched);
        await detail.GetAsync("show");
        Assert.Equal(3, handler.Requests.Count);
    }

    [Fact]
    public void ARefusedToggleLeavesTheRowAsItWas()
    {
        MediaCard[] row = [Card("a"), Card("b") with { Flags = new(true, false, false), PositionSeconds = 60 }, Card("c")];
        var flags = CardMenu.Toggle(row[1].Flags, CardAction.Watched);
        var toggled = CardMenu.Put(row, CardMenu.Toggled(row[1], flags, CardAction.Watched));
        Assert.Equal(new[] { "a", "b", "c" }, toggled.Select(card => card.ContentId));
        Assert.Equal(new ItemFlags(true, false, true), toggled[1].Flags);
        Assert.Equal(0, toggled[1].PositionSeconds);
        // The menu's card comes back by its id, also where the row has changed under it.
        Assert.Equal(row, CardMenu.Put(toggled, row[1]));
        Assert.Equal(new[] { row[1], row[0] }, CardMenu.Put(new[] { toggled[1], toggled[0] }, row[1]));
        Assert.Equal(60, CardMenu.Toggled(row[1], flags, CardAction.Favorite).PositionSeconds);

        EpisodeCard Episode(string id) => new(id, 1, 1, id, null, null, null, 45, 0.4, Played: false) { ResumeSeconds = 900 };
        EpisodeCard[] season = [Episode("e1"), Episode("e2")];
        var watched = CardMenu.Put(season, season[1].WithPlayed(true));
        Assert.Equal(new[] { false, true }, watched.Select(episode => episode.Played));
        Assert.Equal(season, CardMenu.Put(watched, season[1]));
    }

    [Fact]
    public async Task FailedWritePropagatesWithoutChangingTheSnapshot()
    {
        var handler = new StubHandler().Enqueue(HttpStatusCode.InternalServerError, """{"title":"Write failed","status":500}""");
        var (_, detail) = Feeds(handler);
        var flags = new ItemFlags(false, false, false);
        await Assert.ThrowsAnyAsync<ApiException>(() => CardMenu.ToggleAsync(detail, "item", flags, CardAction.Watched));
        Assert.False(flags.Played);
        Assert.Throws<ArgumentOutOfRangeException>(() => CardMenu.Toggle(flags, CardAction.Play));
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public async Task DismissalSendsOnlyTheCorrectObservedAnchor(bool progress)
    {
        var handler = new StubHandler().Enqueue(HttpStatusCode.NoContent, "");
        var (browse, _) = Feeds(handler);
        var card = Card("episode", "episode", "show") with { ProgressUpdatedAt = progress ? Stamp : null };
        await browse.DismissFromHomeAsync(card);
        var request = handler.Requests.Single();
        Assert.Equal(HttpMethod.Put, request.Method);
        Assert.Equal($"/api/v2/home/dismissals/{(progress ? "continue_watching" : "next_up")}/episode", request.RequestUri!.AbsolutePath);
        using var body = JsonDocument.Parse(handler.RequestBodies.Single()!);
        if (progress)
        {
            Assert.Equal(Stamp, body.RootElement.GetProperty("progress_updated_at").GetDateTimeOffset());
            Assert.False(body.RootElement.TryGetProperty("series_id", out _));
        }
        else
        {
            Assert.Equal("show", body.RootElement.GetProperty("series_id").GetString());
            Assert.False(body.RootElement.TryGetProperty("progress_updated_at", out _));
        }
    }

    [Fact]
    public async Task InvalidDismissalNeverSendsARequestAndFailedDismissalPropagates()
    {
        var handler = new StubHandler().Enqueue(HttpStatusCode.Conflict, """{"title":"Progress changed","status":409}""");
        var (browse, _) = Feeds(handler);
        await Assert.ThrowsAsync<ArgumentException>(() => browse.DismissFromHomeAsync(Card()));
        await Assert.ThrowsAsync<ArgumentException>(() => browse.DismissFromHomeAsync(Card("") with { ProgressUpdatedAt = Stamp }));
        Assert.Empty(handler.Requests);
        await Assert.ThrowsAnyAsync<ApiException>(() => browse.DismissFromHomeAsync(Card() with { ProgressUpdatedAt = Stamp }));
        Assert.Single(handler.Requests);
    }

    [Fact]
    public async Task EpisodeFavoriteReadsMembershipAndTreatsOnly404AsAbsent()
    {
        var handler = new StubHandler()
            .Enqueue("""{"item_id":"e"}""")
            .Enqueue(HttpStatusCode.NotFound, """{"status":404}""")
            .Enqueue(HttpStatusCode.InternalServerError, """{"status":500}""");
        var (_, detail) = Feeds(handler);
        Assert.True(await detail.IsFavoriteAsync("e"));
        Assert.False(await detail.IsFavoriteAsync("e"));
        await Assert.ThrowsAnyAsync<ApiException>(() => detail.IsFavoriteAsync("e"));
    }

    [Fact]
    public void CatalogConversionPreservesMenuFlagsAndDismissalAnchors()
    {
        var (browse, _) = Feeds(new StubHandler());
        var card = browse.ToCard(new Api.Models.CatalogItem
        {
            ContentId = "e",
            Type = "episode",
            SeriesId = "show",
            UserState = new Api.Models.CatalogItemUserState { Played = true, IsFavorite = true, InWatchlist = true },
            PositionSeconds = 80,
            ProgressUpdatedAt = Stamp,
        });
        Assert.Equal(new(true, true, true), card.Flags);
        Assert.Equal(80, card.PositionSeconds);
        Assert.Equal(Stamp, card.ProgressUpdatedAt);
        Assert.Equal("continue_watching", HomeCardDismissal.For(card)!.Surface);
    }

    [Fact]
    public async Task SearchAndPersonSnapshotsKeepOrderAndPagingAfterCardActions()
    {
        using var pages = new TestGridPages();
        using var page = await pages.PageAsync(["first", "neighbor"], "next", total: 100);
        using var search = new SearchResults();
        var request = search.BeginSearch("title", SearchMediaFilter.Movies)!;
        Assert.True(search.ApplyPage(request, page));
        using var works = new PersonWorks();
        Assert.True(works.Apply(works.Begin(PersonMediaFilter.All, showAudiobooks: true), page));
        static ItemFlags Flags(GridList list, int index) => list.Cards!.Card(index) is { } card
            ? new(card.InWatchlist, card.Favorite, card.Played) : throw new InvalidOperationException("no card");
        foreach (var list in new GridList[] { search, works })
        {
            list.SetFlags(new("first", InWatchlist: true, Favorite: true, Played: true, ClearProgress: true));
            list.SetFlags(new("absent", InWatchlist: true, Favorite: true, Played: true, ClearProgress: true));
            Assert.Equal(["first", "neighbor"], list.Cards.Ids());
            Assert.Equal(new(true, true, true), Flags(list, 0));
            Assert.Equal(new(false, false, false), Flags(list, 1));

            // The server refused it.
            list.RestoreFlags("first");
            list.RestoreFlags("absent");
            Assert.Equal(["first", "neighbor"], list.Cards.Ids());
            Assert.Equal(new(false, false, false), Flags(list, 0));
        }
        Assert.Equal(request.Read.Generation, search.Generation);
        Assert.Equal(100, search.Total);
        Assert.Equal(100, works.Total);
        Assert.True(JsonElement.DeepEquals(page.Next!.Next, search.BeginMore()!.Read.After!.Next));
        Assert.True(JsonElement.DeepEquals(page.Next.Next, works.BeginMore()!.Read.After!.Next));
    }

    private static (BrowseFeed Browse, DetailFeed Detail) Feeds(StubHandler handler)
    {
        var server = new Uri("https://silo.example.com");
        var connection = new SiloConnection(server, new ClientIdentity("d", "x", "xbox", "Bale"), transport: handler);
        var browse = new BrowseFeed(connection.Api, server);
        return (browse, new DetailFeed(connection.Api, browse));
    }
}
