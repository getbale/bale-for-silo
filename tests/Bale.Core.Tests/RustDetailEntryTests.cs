using Bale.Core.Api.Models;
using Bale.Core.Detail;
using Bale.Core.Native;
using Bale.Core.Playback;
using Bale.Xbox;
using Bale.Xbox.Services;
using static Bale.Core.Tests.TitlePageTests;

namespace Bale.Core.Tests;

/// <summary>What a title page's entry in the back stack keeps for the next view, and what it takes from the player.</summary>
[Collection("What the player left")]
public sealed class RustDetailEntryTests
{
    /// <summary>
    /// silo-roku 3ae62aa: the server holds the choice made in the player, so the page's older one must not play instead of it.
    /// </summary>
    [Theory]
    [InlineData("show", "show", true)]
    [InlineData("1-1", "show", true)]
    [InlineData("show", "film", false)]
    public void AChoiceThePlayerSavedClearsThePagesPick(string opened, string savedFor, bool isCleared) => PageThread.Run(async () =>
    {
        using var silo = new Silo();
        using var entry = new RustDetailEntry(opened);
        var page = await VisitAsync(entry, silo);
        page.GoBy(English);
        page.Pick(PlaybackSelectorKind.Subtitles, new("Off", "", false, TrackIndex: -1));
        page.Detach();
        async Task<int?> SubtitleAsync() => (await page.LaunchAsync("1-1"))!.Selection.SubtitleIndex;
        // A visit to another title is none to the player.
        entry.TakeReturn();
        Assert.Equal(-1, await SubtitleAsync());

        TrackChoiceReturn.Record(TitleTestSupport.TrackWrite(savedFor, new SubtitlePreferenceUpdate()));
        entry.TakeReturn();
        // Auto's is the English one, which comes after the external French one.
        Assert.Equal(isCleared ? 1 : -1, await SubtitleAsync());
        Assert.Null(TrackChoiceReturn.Take(savedFor));
    });

    [Theory]
    [InlineData("show")]
    [InlineData("1-1")]
    public void ThePageLandsOnceOnWhatThePlayerLeft(string opened) => PageThread.Run(async () =>
    {
        using var silo = new Silo();
        using var entry = new RustDetailEntry(opened);
        (await VisitAsync(entry, silo)).Detach();
        SeriesReturn.Record(new("show", "2-2", 2));
        var page = await VisitAsync(entry, silo);
        Assert.Equal("2-2", page.Play()!.Id);
        page.Tell(new TitlePageEvent.Focus("episodes", "2-1", Column: 2));
        page.Detach();
        Assert.Equal("2-1", (await VisitAsync(entry, silo)).Play()!.Id);
    });

    [Fact]
    public void WhatThePlayerLeftIsGoneOnceAnotherTitlesPageIsShown() => PageThread.Run(async () =>
    {
        using var silo = new Silo();
        using var entry = new RustDetailEntry("show");
        (await VisitAsync(entry, silo)).Detach();
        SeriesReturn.Record(new("show", "2-2", 2));
        using var other = new RustDetailEntry("film");
        other.TakeReturn();
        Assert.Equal("1-1", (await VisitAsync(entry, silo)).Play()!.Id);
    });

    [Fact]
    public void AReturnFromThePlayerReadsTheTitleAgainAndTheNextOneDoesNot() => PageThread.Run(async () =>
    {
        using var silo = new Silo();
        using var entry = new RustDetailEntry("show");
        var page = await VisitAsync(entry, silo);
        Task<int> Reads() => ReadsAsync(silo);
        Assert.Equal(1, await Reads());
        page.Detach();
        page = await VisitAsync(entry, silo);
        Assert.Equal(1, await Reads());

        entry.Starts("1-1");
        page.Detach();
        page = await VisitAsync(entry, silo);
        await UntilAsync(() => silo.Asked.Count(asked => asked == ReadsTheTitle) == 2);
        page.Detach();
        await VisitAsync(entry, silo);
        Assert.Equal(2, await Reads());
    });

    [Fact]
    public void ThePageOpensOnTheEpisodeTheEntryNames() => PageThread.Run(async () =>
    {
        using var silo = new Silo();
        using var entry = new RustDetailEntry("show", "series", 4, "4-2");
        Assert.Null(entry.Ids);
        Assert.Equal("4-2", entry.Episode);
        var view = new View();
        entry.TakeReturn();
        var page = entry.Show(silo.Client, view);
        Assert.Equal("loading series", Assert.Single(view.Shown));
        await view.UntilComplete(page);
        Assert.Equal(("show", "4-2"), (entry.Ids!.Title, page.Play()!.Id));
        page.Tell(new TitlePageEvent.Focus("episodes", "5-1", Column: 6));
        Assert.Equal("5-1", entry.Episode);
    });

    [Fact]
    public void AChainOfSimilarTitlesAddsOnePage() => PageThread.Run(async () =>
    {
        using var silo = new Silo();
        // An episode's page shows its series, which is the title the chain starts with then.
        using var start = new RustDetailEntry("1-1");
        await VisitAsync(start, silo);
        using var film = new RustDetailEntry("film") { IsSimilar = true };
        Assert.Equal(SimilarTitle.OpensOnTop, start.Choose("film", below: null));
        Assert.Equal(SimilarTitle.OpensOnTop, start.Choose("film", below: film));
        Assert.Equal(SimilarTitle.TakesThePlace, film.Choose("other", below: start));
        Assert.Equal(SimilarTitle.IsBelow, film.Choose("show", below: start));
        // The page below may have no title yet, or be no title's.
        Assert.Equal(SimilarTitle.IsBelow, film.Choose("other", below: new RustDetailEntry("other")));
        Assert.Equal(SimilarTitle.TakesThePlace, film.Choose("show", below: null));
    });

    [Fact]
    public void AnEntryThatIsEndedKeepsNoPage() => PageThread.Run(async () =>
    {
        using var silo = new Silo();
        // Back before the page came on screen.
        new RustDetailEntry("show").Dispose();
        var entry = new RustDetailEntry("show");
        var page = await VisitAsync(entry, silo);
        entry.Dispose();
        entry.Dispose();
        Assert.Null(entry.Ids);
        Assert.Null(page.Play());
    });

    private const string ReadsTheTitle = "GET catalog/items/show";

    /// <summary>How often the title was read, once what a visit reads would have been asked for.</summary>
    private static async Task<int> ReadsAsync(Silo silo)
    {
        await silo.Client.Detail.LoadAsync("8-2");
        return silo.Asked.Count(asked => asked == ReadsTheTitle);
    }

    /// <summary>What a page does with its entry each time it is shown.</summary>
    private static async Task<TitlePage> VisitAsync(RustDetailEntry entry, Silo silo)
    {
        entry.TakeReturn();
        var view = new View();
        var page = entry.Show(silo.Client, view);
        await view.UntilComplete(page);
        return page;
    }
}
