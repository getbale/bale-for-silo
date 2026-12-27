using System.Text.Json;
using System.Text.Json.Nodes;
using Bale.Core.Browse;
using Bale.Core.Native;

namespace Bale.Core.Tests;

/// <summary>What a landing's rows show, case by case.</summary>
public class LandingRowsTests
{
    private const string Server = "https://silo.example.com";

    private static JsonObject Section(string id, string type, params object[] items) => new()
    {
        ["id"] = id, ["title"] = "Row " + id, ["section_type"] = type, ["items"] = JsonSerializer.SerializeToNode(items),
    };

    private static LandingRows Open(bool titleArt, bool hideUnwatched, string? library, params JsonObject[] sections) =>
        new(BaleCorePage.OpenSections(JsonSerializer.SerializeToUtf8Bytes(new { sections }),
            new(Server, library, titleArt, hideUnwatched ? "hide_unwatched" : "show", null)));

    private static LandingRows Home(params JsonObject[] sections) => Open(titleArt: true, hideUnwatched: false, null, sections);

    private static Uri? Address(string? path) => path is null ? null : new Uri(Server + path);

    private static object Movie(string id) => new { content_id = id, type = "movie" };

    [Fact]
    public void ContinueWatchingIsWideWithTheStillOnTheCardAndTheSeriesInTheHero()
    {
        using var rows = Home(Section("cw", "continue_watching", new
        {
            content_id = "e1", type = "episode", title = "The Rains", series_title = "Dark", item_source = "in_progress",
            position_seconds = 900, duration_seconds = 3600, backdrop_url = "/still.jpg?sig=x", series_backdrop_url = "/series.jpg",
        }), Section("ra", "recently_added", new { content_id = "m1", type = "movie", poster_url = "https://cdn.example.com/p.jpg" }));
        Assert.Equal((true, false), (rows.Rows[0].Wide, rows.Rows[1].Wide));
        var card = rows.Card(0, 0)!;
        Assert.Equal(("Dark", 0.25), (card.Title, card.Progress));
        Assert.Equal((Address("/still.jpg?sig=x"), Address("/series.jpg")), (card.ImageUrl, card.BackdropUrl));
        Assert.Equal((new Uri("https://cdn.example.com/p.jpg"), null), (rows.Card(1, 0)!.ImageUrl, rows.Card(1, 0)!.Progress));
    }

    [Theory]
    [InlineData(true, true, true, "wide", "/wide", null)]
    [InlineData(true, false, true, "logo", "/logo", "/poster")]
    [InlineData(true, false, false, "logo", "/logo", null)]
    [InlineData(false, false, true, "poster", "/poster", null)]
    [InlineData(false, false, false, null, null, null)]
    public void ProgressMovieArtworkUsesTheFirstAvailableFallback(bool showTitleArt, bool hasWide, bool hasPoster,
        string? kind, string? url, string? background)
    {
        using var rows = Open(showTitleArt, hideUnwatched: false, null, Section("cw", "continue_watching", new
        {
            content_id = "m", type = "movie", backdrop_url = hasWide ? "/wide" : null, poster_url = hasPoster ? "/poster" : null, logo_url = "/logo",
        }));
        var card = rows.Card(0, 0)!;
        Assert.Equal((kind, Address(url), Address(background)), (card.Art?.Kind, card.Art?.Url, card.Art?.PosterUrl));
        Assert.Equal(hasWide ? Address("/wide") : null, card.ImageUrl);
    }

    private static LandingRows Episode(string? wide, string? poster, bool hideUnwatched, bool started) =>
        Open(titleArt: true, hideUnwatched, null, Section("nu", "next_up", new
        {
            content_id = "e", type = "episode", backdrop_url = "/still", backdrop_is_episode_still = true, poster_url = "/still",
            poster_is_episode_still = true, series_backdrop_url = wide, series_poster_url = poster,
            item_source = started ? "in_progress" : null, position_seconds = started ? 900 : 0, duration_seconds = 3600,
        }));

    private static (string? Kind, Uri? Url, Uri? Image, Uri? Backdrop) Art(LandingRows rows) =>
        rows.Card(0, 0) is { } card ? (card.Art?.Kind, card.Art?.Url, card.ImageUrl, card.BackdropUrl) : default;

    /// <summary>
    /// A hidden still gives way to the series' wide art, then its poster, never the episode's own, until the episode is
    /// started.
    /// </summary>
    [Theory]
    [InlineData(true, "/wide", "/poster", "wide", "/wide", "/wide", "/wide", "/wide")]
    [InlineData(true, null, "/poster", "poster", "/poster", null, "/still", null)]
    [InlineData(true, null, null, null, null, null, "/still", null)]
    [InlineData(true, "/still", "/poster", "poster", "/poster", null, "/still", null)]
    [InlineData(false, "/wide", "/poster", "still", "/still", "/still", "/wide", "/wide")]
    public void AHiddenStillShowsOnceTheEpisodeIsStarted(bool hide, string? wide, string? poster, string? kind, string? art,
        string? image, string? startedBackdrop, string? backdrop)
    {
        using var started = Episode(wide, poster, hide, started: true);
        Assert.Equal(("still", Address("/still"), Address("/still"), Address(startedBackdrop)), Art(started));
        using var unstarted = Episode(wide, poster, hide, started: false);
        Assert.Equal((kind, Address(art), Address(image), Address(backdrop)), Art(unstarted));
    }

    [Fact]
    public void ALongRowIsCutAtTwentyAndKeepsItsDestination()
    {
        using var rows = Open(titleArt: true, hideUnwatched: false, "12",
            Section("recent", "recently_added", Enumerable.Range(1, 30).Select(id => Movie(id.ToString())).ToArray()));
        var row = Assert.Single(rows.Rows);
        Assert.Equal((20, "recent", "Row recent", "12", true), (row.Cards, row.Id, row.Title, row.LibraryId, row.ExploreAll));
        Assert.Equal("20", rows.Card(0, 19)!.ContentId);
    }

    [Theory]
    [InlineData(false, 1, true, true)]
    [InlineData(false, 20, true, true)]
    [InlineData(true, 1, true, false)]
    [InlineData(false, 1, false, false)]
    public void EveryNonemptyNonfeaturedSectionOffersExploreEvenWhenShort(bool featured, int count, bool section, bool expected)
    {
        // For You's rows have no section, so no page of their own.
        var row = Section(section ? "row" : "", "recent", Enumerable.Range(1, count).Select(id => Movie(id.ToString())).ToArray());
        row["featured"] = featured;
        using var rows = Home(Section("empty", "recent"), row);
        Assert.Equal(expected, Assert.Single(rows.Rows).ExploreAll);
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
        var row = Section("row", type, Enumerable.Range(1, cards).Select(id => Movie(id.ToString())).ToArray());
        row["total_count"] = total;
        row["item_limit"] = limit;
        using var rows = Home(row);
        Assert.Equal(expected, rows.Rows[0].ExploreAll);
    }
}
