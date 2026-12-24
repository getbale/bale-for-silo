using Bale.Core.Detail;
using Bale.Core.Native;

namespace Bale.Core.Tests;

[CollectionDefinition(nameof(DisplayVersionMatch), DisableParallelization = true)]
public sealed class DisplayVersionMatchCollection;

/// <summary>Auto goes by the connected display, which is the whole app's: no other test runs meanwhile.</summary>
[Collection(nameof(DisplayVersionMatch))]
public sealed class TitlePageDisplayTests
{
    /// <summary>In the app's first seconds the display isn't known yet, and it may be another one after a visit elsewhere.</summary>
    [Fact]
    public void ADisplayThatIsKnownLateIsWhatAutoGoesBy() => TitlePageTests.PageThread.Run(async () =>
    {
        using var silo = new TitlePageTests.Silo();
        using var page = silo.Page();
        page.GoBy(TitlePageTests.English);
        var view = await silo.ShowAsync(page);
        Assert.Equal("English 5.1 · Subtitles English · 4K", view.Hero("details"));
        var title = (await page.LaunchAsync("1-1"))!.Title;
        try
        {
            DisplayVersionMatch.Current = new(1080, []);
            view.Shown.Clear();
            // Its file for this display has no tracks.
            Assert.Equal(-1, (await page.LaunchAsync("1-1"))!.Selection.SubtitleIndex);
            Assert.Equal("top", Assert.Single(view.Shown));
            Assert.Equal("Subtitles off · HD", view.Hero("details"));
            Assert.Equal("Auto · 1080P", page.More().Rows.Single(row => row.Selector == PlaybackSelectorKind.Version).Value);
            Assert.Equal(-1, title.Files.Launch(TitlePageTests.English).SubtitleIndex);

            DisplayVersionMatch.Current = null;
            page.Tell(new TitlePageEvent.Key());
            Assert.Equal("English 5.1 · Subtitles English · 4K", view.Hero("details"));
            Assert.Equal(1, title.Files.Launch(TitlePageTests.English).SubtitleIndex);
        }
        finally
        {
            DisplayVersionMatch.Current = null;
        }
    });
}
