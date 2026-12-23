using System.Text.Json;
using Bale.Core.Api.Models;
using Bale.Core.Browse;
using Bale.Core.Detail;
using Bale.Core.Settings;

namespace Bale.Core.Tests;

public class RustDetailItemsTests
{
    private static ItemDetail Movie(double? resume = null, bool onList = false, params CastMember[] cast) =>
        new("m", "movie", "Movie: Part Two", null, new Uri("https://art.example/logo.png"), new Uri("https://art.example/back.jpg"),
            null, "Overview", [], null, [], [], "Directed by X", cast, null, "m", null, resume, new(onList, false, false), [])
        {
            DurationSeconds = 6000,
        };

    [Fact]
    public void AFreshMovieHasPlayWatchlistAndMore()
    {
        var actions = RustDetailItems.Actions(Movie(), hasTrailer: false);
        Assert.Equal(["play", "watchlist", "more"], actions.Select(action => action.Kind));
        Assert.Equal("Play", actions[0].Label);
        Assert.Null(actions[0].Detail);
        Assert.Null(actions[0].Progress);
        Assert.False(actions[1].On);
    }

    [Fact]
    public void AStartedMovieResumesWithItsTimeLeftAndOffersStartOverAndTheTrailer()
    {
        var actions = RustDetailItems.Actions(Movie(resume: 1500, onList: true), hasTrailer: true);
        Assert.Equal(["play", "restart", "trailer", "watchlist", "more"], actions.Select(action => action.Kind));
        Assert.Equal("Resume", actions[0].Label);
        Assert.Equal("75 min left", actions[0].Detail);
        Assert.Equal(0.25, actions[0].Progress);
        Assert.Equal("Start Over", actions[1].Label);
        Assert.True(actions[3].On);
    }

    [Fact]
    public void SavedPointFollowsTheEditionAcrossVersions()
    {
        var original = new FileVersion { FileId = "1" };
        var alternate = new FileVersion { FileId = "2" };
        var extended = new FileVersion { FileId = "3", EditionKey = "extended" };
        FileVersion[] files = [original, alternate, extended];
        var saved = Movie(resume: 600) with { Versions = files, LastFileId = "1", LastEditionKey = "extended" };

        var actions = RustDetailItems.Actions(saved, false);
        Assert.Equal("Play", actions[0].Label);
        Assert.Null(actions[0].Detail);
        Assert.Null(actions[0].Progress);
        Assert.DoesNotContain(actions, action => action.Kind == "restart");
        Assert.Equal(600, PlayLabel.ResumeFor(saved, null, selection: new PlaybackSelection(FileId: "2")));
        Assert.Equal(0, PlayLabel.StartOverrideFor(saved, new PlaybackSelection(FileId: "3")));
        Assert.Equal(600, PlayLabel.ResumeFor(saved with { LastFileId = "4" }, null));
        Assert.Null(PlayLabel.ResumeFor(saved with { LastFileId = "4", LastEditionKey = "", Versions = [extended] }, null));
    }

    [Fact]
    public void SavedPointFollowsTheSamePartAndPresentationAcrossEncodes()
    {
        static FileVersion Part(string id, long index, string group) => new()
        {
            FileId = id, PresentationPartIndex = index, PresentationGroupKey = group, PresentationPartTotal = 2,
        };
        var first = Part("1", 1, "cut");
        var second = Part("2", 2, "cut");
        var alternate = Part("3", 2, "cut");
        var other = Part("4", 2, "other");
        var saved = Movie(resume: 600) with { Versions = [first, second, alternate, other], LastFileId = "2" };
        Assert.Null(PlayLabel.ResumeFor(saved, null, selection: new PlaybackSelection(FileId: "1")));
        Assert.Null(PlayLabel.ResumeFor(saved, null, selection: new PlaybackSelection(FileId: "4")));
        Assert.Equal(600, PlayLabel.ResumeFor(saved, null, selection: new PlaybackSelection(FileId: "3")));
    }

    [Fact]
    public void SeriesPlayUsesTheEpisodesSelectedEditionAndHistory()
    {
        var series = Movie(resume: 900) with { Type = "series", LastEditionKey = "extended" };
        var episode = new EpisodeCard("e", 2, 5, "T", null, null, null, null, null, false) { ResumeSeconds = 600 };
        var episodeDetail = Movie(resume: 600) with
        {
            Type = "episode", ContentId = "e", LastFileId = "1",
            Versions = [new() { FileId = "1" }, new() { FileId = "2", EditionKey = "extended" }],
        };
        Assert.Equal("Resume S02E05", RustDetailItems.Actions(series, false, episode, episodeDetail, new("1"))[0].Label);
        Assert.Equal("Play S02E05", RustDetailItems.Actions(series, false, episode, episodeDetail, new("2"))[0].Label);
        // Marked watched on the page: the detail read earlier still has the old position.
        Assert.Equal("Play S02E05", RustDetailItems.Actions(series, false, episode.WithPlayed(true), episodeDetail, new("1"))[0].Label);
    }

    [Fact]
    public void TheJsonCarriesTheHeroActionsAndCastRolesAndDropsEmptySections()
    {
        var detail = Movie(null, false, new CastMember("Ann", "Pilot", new Uri("https://art.example/ann.jpg")) { PersonId = "p1" },
            new CastMember("Bob", null, null));
        var hero = RustDetailItems.Hero(detail, "Directed by X");
        var sections = new[]
        {
            RustDetailItems.Cast(detail),
            RustDetailItems.Posters("Related Movies", [], _ => Array.Empty<RustGridBadge>()),
        };
        using var json = JsonDocument.Parse(RustDetailItems.Json(hero, RustDetailItems.Actions(detail, false), sections, null,
            CardOverlayPreset.Classic));
        var root = json.RootElement;
        Assert.Equal("MOVIE", root.GetProperty("hero").GetProperty("title").GetString());
        Assert.Equal("PART TWO", root.GetProperty("hero").GetProperty("subtitle").GetString());
        Assert.Equal("https://art.example/back.jpg", root.GetProperty("hero").GetProperty("backdrop").GetString());
        Assert.Equal("play", root.GetProperty("actions")[0].GetProperty("kind").GetString());
        var only = Assert.Single(root.GetProperty("sections").EnumerateArray());
        Assert.Equal("cast", only.GetProperty("shape").GetString());
        Assert.Equal("2", only.GetProperty("count").GetString());
        var cards = only.GetProperty("cards");
        Assert.Equal("p1", cards[0].GetProperty("id").GetString());
        Assert.Equal("Ann", cards[0].GetProperty("title").GetString());
        Assert.Equal("Pilot", cards[0].GetProperty("role").GetString());
        Assert.Equal("cast:1", cards[1].GetProperty("id").GetString());
        Assert.Equal("", cards[1].GetProperty("role").GetString());
    }

    private static RustDetailSection Posters(string title, int count) => new(title, null, "poster",
        Enumerable.Range(0, count).Select(i => new RustGridItem($"{title}{i}", "t", "t", null, null, false, null,
            Array.Empty<RustGridBadge>())).ToList(), Array.Empty<string>());

    [Fact]
    public void AFocusedRelatedCardStaysOnRelatedWhenTheCollectionsRowArrivesBeforeIt()
    {
        // Back from a related title: Related (focus on its second card) loaded before the collections row.
        var focus = ("related", 1);
        var before = new[] { "cast", "trailers", "related" };
        Assert.Equal((2, 1), RustDetailItems.FocusOf(before, [Posters("c", 9), Posters("t", 9), Posters("r", 12)], focus));
        var after = new[] { "cast", "trailers", "collections", "related" };
        Assert.Equal((3, 1), RustDetailItems.FocusOf(after,
            [Posters("c", 9), Posters("t", 9), Posters("a", 3), Posters("r", 12)], focus));
    }

    private static MediaCard Card(string id) =>
        new(id, "movie", id, null, null, null, null, null, null, null, null, null, null, [], null, null, null);

    private static ItemCollectionsRow Collections(MediaCard? preview) =>
        new(preview is null ? ItemCollectionsRow.AlsoInTitle : "Set", [Card("a"), Card("b")], preview, new Dictionary<string, string>());

    private static RustDetailSection CollectionsSection(ItemCollectionsRow row) =>
        RustDetailItems.Supporting(Movie(), row, [], _ => []).Single(entry => entry.Kind == "collections").Section;

    [Fact]
    public void OneCollectionsPreviewEndsWithExploreAllWhichBackReturnsTo()
    {
        var preview = CollectionsSection(Collections(Card("set")));
        Assert.Equal(["a", "b", ItemCollectionsRow.ExploreAllKey], preview.Cards.Select(card => card.Id));
        Assert.Equal((0, 2), RustDetailItems.FocusOf(["collections"], [preview], ("collections", 2)));
        using var json = JsonDocument.Parse(RustDetailItems.Json(RustDetailItems.Hero(Movie(), ""), [], [preview], null,
            CardOverlayPreset.Classic));
        var cards = json.RootElement.GetProperty("sections")[0].GetProperty("cards").EnumerateArray();
        Assert.Equal([false, false, true], cards.Select(card => card.TryGetProperty("explore", out var explore) && explore.GetBoolean()));

        // "Also in" shows every collection: nothing more to open.
        Assert.Equal(["a", "b"], CollectionsSection(Collections(null)).Cards.Select(card => card.Id));
    }

    // Owner, 2026-12-02: a leaf page's first row is cast if present, else trailers; Collections and More Like This
    // (posters) follow them, and the Details facts come last. A series has its collections after the cast (ui-pages B.1).
    [Theory]
    [InlineData("movie", "cast trailers collections related details")]
    [InlineData("series", "cast collections trailers related details")]
    public void ASeriesShowsItsCollectionsAfterTheCastAndAMovieAfterItsTrailers(string type, string order)
    {
        var detail = Movie() with { Type = type };
        Assert.Equal(order, string.Join(' ', RustDetailItems.Supporting(detail, Collections(null), [], _ => []).Select(entry => entry.Kind)));
        Assert.Equal("cast trailers related details",
            string.Join(' ', RustDetailItems.Supporting(detail, null, [], _ => []).Select(entry => entry.Kind)));
    }

    /// <summary>Each section's heading in the page's JSON, and its <paramref name="field"/> when it has one.</summary>
    private static IEnumerable<(string? Title, string? Value)> SectionField(IReadOnlyList<RustDetailSection> sections, string field)
    {
        using var json = JsonDocument.Parse(RustDetailItems.Json(RustDetailItems.Hero(Movie(), ""), [], sections, null,
            CardOverlayPreset.Classic));
        return json.RootElement.GetProperty("sections").EnumerateArray().Select(section =>
            (section.GetProperty("title").GetString(), section.TryGetProperty(field, out var value) ? value.ToString() : null)).ToList();
    }

    private static List<RustDetailSection> AllRows()
    {
        var detail = Movie(null, false, new CastMember("Ann", null, null)) with
        {
            Trailers = [new TrailerCard("t", "Teaser", null, null, new RemoteVideoSource("YouTube", "k"))],
            Details = [new DetailFact("Studio", "B")],
        };
        return RustDetailItems.Supporting(detail, Collections(null), [Card("r")], _ => []).Select(entry => entry.Section).ToList();
    }

    [Fact]
    public void OnlyTheTrailersCarryThePlaySign()
    {
        Assert.Equal([("Cast & Crew", null), ("Trailers & More", "True"), (ItemCollectionsRow.AlsoInTitle, null),
            (Movie().SimilarTitle, null), ("Details", null)], SectionField(AllRows(), "play_sign"));
    }

    [Fact]
    public void EveryRowSaysWhatItIs()
    {
        var tabs = RustDetailItems.SeasonTabs([new SeasonChoice(1, "Season 1", 1)]);
        var episodes = RustDetailItems.Episodes(tabs, [], 0, null, Movie() with { Type = "series" }, true, EpisodeImagePreference.Unknown);
        Assert.Equal(["episodes", "cast", "trailers", "collections", "related", "details"],
            SectionField([episodes, .. AllRows()], "kind").Select(section => section.Value));
    }

    [Fact]
    public void ASeasonTabTellsNarratorTheFullCount()
    {
        var tabs = RustDetailItems.SeasonTabs([
            new SeasonChoice(11, "Season 11", 13) { WatchedCount = 9, UnplayedCount = 4 },
            new SeasonChoice(12, "Season 12", 1),
        ]);
        var section = new RustDetailSection("Episodes", null, "wide", [], []) { Tabs = tabs };
        using var json = JsonDocument.Parse(RustDetailItems.Json(RustDetailItems.Hero(Movie(), ""), [], [section], null,
            CardOverlayPreset.Classic));
        var sent = json.RootElement.GetProperty("sections")[0].GetProperty("tabs");
        Assert.Equal(["4 left", "1 episode"], sent.EnumerateArray().Select(tab => tab.GetProperty("count").GetString()));
        Assert.Equal(["4 episodes left", "1 episode"], sent.EnumerateArray().Select(tab =>
            tab.TryGetProperty("accessible_count", out var count) ? count.GetString() : null));
    }

    [Fact]
    public void AFailedActionsMessageTakesTheDetailsLine()
    {
        var hero = RustDetailItems.Hero(Movie(), "Directed by X · English 5.1 · Subtitles off · HD", credit: "Directed by X");
        Assert.Same(hero, hero.WithAlert(string.Empty));
        using var json = JsonDocument.Parse(RustDetailItems.Json(hero.WithAlert("Couldn't update that. Try again."), [], [], null,
            CardOverlayPreset.Classic));
        var sent = json.RootElement.GetProperty("hero");
        Assert.Equal("Couldn't update that. Try again.", sent.GetProperty("alert").GetString());
        Assert.Equal(["", ""], new[] { "details", "credit" }.Select(key => sent.TryGetProperty(key, out var text) ? text.GetString() : ""));
    }

    [Fact]
    public void AButtonThatHadFocusIsFoundAgainByItsKind()
    {
        var fresh = RustDetailItems.Actions(Movie(), hasTrailer: true);
        var started = RustDetailItems.Actions(Movie(600), hasTrailer: true);
        // Start Over came: Watchlist is one further.
        Assert.Equal((2, 3), (RustDetailItems.ActionOf(fresh, "watchlist"), RustDetailItems.ActionOf(started, "watchlist")));
        // Start Over comes with the episode's detail: a return waits for it.
        Assert.Equal((1, null), (RustDetailItems.ActionOf(started, "restart"), RustDetailItems.ActionOf(fresh, "restart")));
        Assert.Null(RustDetailItems.ActionOf(fresh, null));
        Assert.Null(RustDetailItems.ActionOf([], "play"));
    }

    [Fact]
    public void AFocusWhoseSectionIsMissingOrShorterIsNone()
    {
        Assert.Null(RustDetailItems.FocusOf(["cast"], [Posters("c", 9)], ("related", 1)));
        Assert.Null(RustDetailItems.FocusOf(["related"], [Posters("r", 1)], ("related", 1)));
        Assert.Null(RustDetailItems.FocusOf(["related"], [Posters("r", 3)], null));
    }

    [Fact]
    public void TheDetailsFactsAreOneStopWithTheirRowsAndNoCards()
    {
        var facts = new RustDetailSection("Details", null, "facts", Array.Empty<RustGridItem>(), Array.Empty<string>(),
            [new DetailFact("Director", "A"), new DetailFact("Studio", "B")]);
        Assert.Equal(1, facts.Stops);
        Assert.Equal(0, (facts with { Facts = [] }).Stops);
        Assert.Equal((1, 0), RustDetailItems.FocusOf(["related", "details"], [Posters("r", 3), facts], ("details", 0)));
        Assert.Null(RustDetailItems.FocusOf(["details"], [facts], ("details", 1)));
        var hero = RustDetailItems.Hero(Movie(), "");
        using var doc = JsonDocument.Parse(RustDetailItems.Json(hero, [], [facts], null, CardOverlayPreset.Classic));
        var section = doc.RootElement.GetProperty("sections")[0];
        Assert.Equal("facts", section.GetProperty("shape").GetString());
        Assert.Equal(0, section.GetProperty("cards").GetArrayLength());
        Assert.Equal("Studio", section.GetProperty("facts")[1].GetProperty("label").GetString());
        Assert.Equal("B", section.GetProperty("facts")[1].GetProperty("value").GetString());
    }

    [Fact]
    public void TheEpisodeRailCarriesItsTabsSeasonsAndRememberedCard()
    {
        var series = Movie() with { Type = "series" };
        var tabs = RustDetailItems.SeasonTabs([
            new SeasonChoice(1, "Season 1", 2) { WatchedCount = 1, UnplayedCount = 1 },
            new SeasonChoice(2, "Season 2", 1),
        ]);
        Assert.Equal(("1 left", 0.5), (tabs[0].Count, tabs[0].Watched));
        Assert.Equal(("1 episode", 0.0), (tabs[1].Count, tabs[1].Watched));
        EpisodeCard Episode(long season, long number) =>
            new($"e{season}{number}", season, number, $"T{number}", null, null, null, null, null, false);
        var section = RustDetailItems.Episodes(tabs, [(0, Episode(1, 1)), (0, Episode(1, 2)), (1, Episode(2, 1))], 1, 2, series, true,
            EpisodeImagePreference.Unknown);
        Assert.Equal("1  T1", section.Cards[0].Title);
        Assert.True(section.Shown);
        Assert.True((section with { Cards = [] }).Shown);
        using var json = JsonDocument.Parse(RustDetailItems.Json(RustDetailItems.Hero(series, ""), [], [section], null,
            CardOverlayPreset.Classic));
        var row = json.RootElement.GetProperty("sections")[0];
        Assert.Equal(2, row.GetProperty("tabs").GetArrayLength());
        Assert.Equal("1 left", row.GetProperty("tabs")[0].GetProperty("count").GetString());
        Assert.Equal(1, row.GetProperty("selected").GetInt32());
        Assert.Equal(2, row.GetProperty("remember").GetInt32());
        Assert.Equal(1, row.GetProperty("cards")[2].GetProperty("season").GetInt32());
        using var loading = JsonDocument.Parse(RustDetailItems.Json(RustDetailItems.Hero(series, ""), [],
            [section with { Skeletons = (0, 3), RememberSlot = 0 }], null, CardOverlayPreset.Classic));
        var next = loading.RootElement.GetProperty("sections")[0];
        Assert.Equal(3, next.GetProperty("skeletons_after").GetInt32());
        Assert.False(next.TryGetProperty("skeletons_before", out _));
        Assert.Equal(0, next.GetProperty("remember_slot").GetInt32());
    }

    [Fact]
    public void AStilllessEpisodeGetsTheSeriesLogoOverItsWideArtElsePosterElseRestFill()
    {
        var logo = new Uri("https://example.test/logo.png");
        var wide = new Uri("https://example.test/wide.jpg");
        var poster = new Uri("https://example.test/poster.jpg");
        var series = Movie() with { Type = "series", LogoUrl = logo, SeriesPosterUrl = poster, EpisodeRailBackdropUrl = wide };
        var tabs = RustDetailItems.SeasonTabs([new SeasonChoice(1, "Season 1", 1)]);
        var episode = new EpisodeCard("e", 1, 1, "T", null, null, null, null, null, false);
        RustDetailSection Rail(ItemDetail s, bool titleArt = true) =>
            RustDetailItems.Episodes(tabs, [(0, episode)], 0, null, s, titleArt, EpisodeImagePreference.Unknown);

        var rail = Rail(series);
        Assert.Null(rail.Cards[0].Picture);
        Assert.Equal(new RustTitleArt(logo.ToString(), wide.ToString()), rail.TitleArt[0]);
        using var json = JsonDocument.Parse(RustDetailItems.Json(RustDetailItems.Hero(series, ""), [], [rail], null,
            CardOverlayPreset.Classic));
        var art = json.RootElement.GetProperty("sections")[0].GetProperty("cards")[0].GetProperty("title_art");
        Assert.Equal(logo.ToString(), art.GetProperty("logo").GetString());
        Assert.Equal(wide.ToString(), art.GetProperty("background").GetString());

        Assert.Equal(poster.ToString(), Rail(series with { EpisodeRailBackdropUrl = null }).TitleArt[0]?.Background);
        Assert.Null(Rail(series with { EpisodeRailBackdropUrl = null, SeriesPosterUrl = null }).TitleArt[0]?.Background);
        // Title art off (owner 12-12): no logo, the wide art blurred and dimmed; no wide art, the empty card.
        var off = Rail(series, titleArt: false);
        Assert.Null(off.Cards[0].Picture);
        Assert.Equal(new RustTitleArt(string.Empty, wide.ToString()), off.TitleArt[0]);
        var bare = Rail(series with { EpisodeRailBackdropUrl = null }, titleArt: false);
        Assert.Null(bare.Cards[0].Picture);
        Assert.Null(bare.TitleArt[0]);
    }

    [Fact]
    public void ASeriesPlaysItsRememberedEpisode()
    {
        var series = Movie() with { Type = "series" };
        var episode = new EpisodeCard("e", 2, 5, "T", null, null, null, null, null, false);
        var play = RustDetailItems.Actions(series, false, episode)[0];
        Assert.Equal("Play S02E05", play.Label);
    }
}
