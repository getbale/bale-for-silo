using System.Diagnostics;
using Bale.Core.Detail;
using Bale.Core.Native;

namespace Bale.Core.Tests;

// The viewer leaves the page and comes back to it, or never does.
public sealed partial class TitlePageTests
{
    private const string ReadsTheTitle = "GET catalog/items/show";

    [Fact]
    public void WhatAReturnReadsWaitsForAWriteOnItsWay() => PageThread.Run(async () =>
    {
        using var silo = new Silo();
        using var page = silo.Page();
        await silo.ShowAsync(page);
        page.Detach();
        var answer = silo.Hold("watched/1-1");
        var write = silo.Client.Detail.SetPlayedAsync("1-1", true);
        var view = new View();
        page.Attach(view);
        Assert.Equal("all", Assert.Single(view.Shown));
        Assert.False(view.Card("1-1")["watched"]!.GetValue<bool>());
        await UntilAsync(() => silo.Asked[^1] == "POST watched/1-1");
        await Task.Delay(100);
        Assert.Equal("POST watched/1-1", silo.Asked[^1]);

        answer.SetResult();
        await write;
        await view.Until(() => view.Card("1-1")["watched"]!.GetValue<bool>());
        Assert.Empty(silo.Failures);
    });

    [Fact]
    public void AWriteThatNeverEndsHoldsAReturnForAMoment() => PageThread.Run(async () =>
    {
        using var silo = new Silo();
        using var page = silo.Page();
        await silo.ShowAsync(page);
        page.Detach();
        silo.Hold("favorites/show");
        var write = silo.Client.Detail.SetFavoriteAsync(Series, true);
        var held = Stopwatch.StartNew();
        page.Attach(new View());
        await UntilAsync(() => silo.Asked.Count(asked => asked == ReadsTheTitle) == 2);
        Assert.True(held.Elapsed > DetailFeed.TrackChoiceSettleTimeout * 0.9);
        Assert.False(write.IsCompleted);
    });

    [Theory]
    [InlineData("nothing", 1)]
    [InlineData("another page wrote a flag", 2)]
    [InlineData("this page's write has ended", 2)]
    [InlineData("something was played", 2)]
    [InlineData("this page started the player", 2)]
    public void AReturnReadsTheTitleAgainWhenSomethingHasChanged(string since, int reads) => PageThread.Run(async () =>
    {
        using var silo = new Silo();
        using var page = silo.Page();
        await silo.ShowAsync(page);
        // What it wrote itself before it was left is no change.
        page.Tell(new TitlePageEvent.Toggle("favorite"));
        await silo.Client.Detail.WhenWritesSettledAsync();
        var write = silo.Hold("watchlist/show");
        if (since == "this page's write has ended") page.Tell(new TitlePageEvent.Toggle("watchlist"));
        page.Detach();
        write.SetResult();
        if (since == "another page wrote a flag") await silo.Client.Detail.SetWatchlistAsync("other", true);
        if (since == "something was played") silo.Client.Detail.NoteChange();
        await silo.Client.Detail.WhenWritesSettledAsync();

        page.Attach(new View(), changed: since == "this page started the player");
        // It starts after what the return reads.
        await silo.Client.Detail.LoadAsync("8-2");
        await UntilAsync(() => silo.Asked.Count(asked => asked == ReadsTheTitle) >= reads);
        Assert.Equal(reads, silo.Asked.Count(asked => asked == ReadsTheTitle));
        Assert.Empty(silo.Failures);
    });

    /// <summary>The page is there before what a return reads: a Play pressed at once must not start at the old position.</summary>
    [Fact]
    public void PlayWaitsForWhatAReturnReads() => PageThread.Run(async () =>
    {
        using var silo = new Silo();
        using var page = silo.Page();
        await silo.ShowAsync(page);
        Assert.Same(page.Line()!.Playing, await page.ReadToPlayAsync("1-1"));
        Assert.Equal("7-2", (await page.ReadToPlayAsync("7-2")).ContentId);

        page.Detach();
        var answer = silo.Hold("watched/1-1");
        var write = silo.Client.Detail.SetPlayedAsync("1-1", true);
        var view = new View();
        page.Attach(view);
        Assert.Equal(600, page.Line()!.Playing!.PlaybackPositionSeconds);
        var read = page.ReadToPlayAsync("1-1");
        await UntilAsync(() => silo.Asked[^1] == "POST watched/1-1");
        await Task.Delay(100);
        Assert.False(read.IsCompleted);
        answer.SetResult();
        await write;
        Assert.Equal(0, (await read).PlaybackPositionSeconds);

        await UntilAsync(() => page.Line()!.Playing!.PlaybackPositionSeconds == 0);
        Assert.Same(page.Line()!.Playing, await page.ReadToPlayAsync("1-1"));
        Assert.Empty(silo.Failures);
    });

    [Fact]
    public void APageThatFailedIsReadAgainOnAReturn() => PageThread.Run(async () =>
    {
        using var silo = new Silo();
        using var page = silo.Page();
        silo.Refuse("catalog/items/show");
        var failed = new View();
        page.Attach(failed);
        await failed.Until(() => failed.Shown.Count > 1);
        page.Detach();
        silo.Refuse("catalog/items/show", status: 200);
        var view = new View();
        page.Attach(view);
        Assert.Equal("loading series", Assert.Single(view.Shown));
        await view.UntilComplete(page);
        Assert.Equal(new[] { "loading series", "error: Down for repairs" }, failed.Shown);
    });

    /// <summary>Its page may still be fading out, and bale_ui asking.</summary>
    [Fact]
    public void AnEndedPageAnswersAsOneWithoutATitle() => PageThread.Run(async () =>
    {
        using var silo = new Silo();
        using var empty = silo.Page();
        var ended = silo.Page();
        var view = await silo.ShowAsync(ended);
        var title = ended.Line()!.Title;
        view.Shown.Clear();
        ended.Dispose();
        foreach (var page in new[] { empty, ended })
        {
            Assert.Null(page.Line());
            Assert.Null(page.Play());
            Assert.Null(page.Card("episodes", "1-1"));
            Assert.Equal(new Uri?[2], page.Pictures(["a", "b"]));
            Assert.Empty(page.More());
            Assert.Null(page.Reader());
            Assert.Null(page.Trailer());
            Assert.Equal(new TitlePageProgress("loading", SeasonsRead: false, PlayLoading: false), page.Progress());
        }
        ended.Tell(new TitlePageEvent.Key());
        ended.TakeTracks(title);
        ended.DrawAll();
        ended.Detach();
        ended.Dispose();
        Assert.Empty(view.Shown);
        Assert.Empty(silo.Failures);
    });
}
