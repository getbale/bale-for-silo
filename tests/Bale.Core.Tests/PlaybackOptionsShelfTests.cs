using Bale.Core.Api.Models;
using Bale.Core.Playback;

namespace Bale.Core.Tests;

public class PlaybackOptionsShelfTests
{
    [Fact]
    public void RowsWalkSidewaysStopAtTheEndsAndUpReturnsToTheTab()
    {
        Assert.Equal(1, PlaybackOptionsShelf.MoveInRow(0, 3, ShelfKey.Right));
        Assert.Null(PlaybackOptionsShelf.MoveInRow(2, 3, ShelfKey.Right));
        Assert.Null(PlaybackOptionsShelf.MoveInRow(0, 3, ShelfKey.Left));
        Assert.Equal(-1, PlaybackOptionsShelf.MoveInRow(1, 3, ShelfKey.Up));
        Assert.Null(PlaybackOptionsShelf.MoveInRow(1, 3, ShelfKey.Down));
        // A disabled pill is stepped over; none left past it, the row stays.
        Assert.Equal(2, PlaybackOptionsShelf.MoveInRow(0, 3, ShelfKey.Right, [true, false, true]));
        Assert.Null(PlaybackOptionsShelf.MoveInRow(1, 3, ShelfKey.Left, [false, true, true]));
        Assert.Null(PlaybackOptionsShelf.MoveInRow(3, 3, ShelfKey.Left));
    }

    [Fact]
    public void StatsPagesFlipAndStopAtTheEnds()
    {
        Assert.Equal(1, PlaybackOptionsShelf.FlipPage(0, 3, forward: true));
        Assert.Null(PlaybackOptionsShelf.FlipPage(2, 3, forward: true));
        Assert.Null(PlaybackOptionsShelf.FlipPage(0, 3, forward: false));
        Assert.Null(PlaybackOptionsShelf.FlipPage(0, 1, forward: true));
        Assert.Equal("‹ 2 / 3 ›", PlaybackOptionsShelf.PageLabel(1, 3));
    }

    [Fact]
    public void ChapterTilesShowNumberAndStart()
    {
        Assert.Equal("03 · 2:31", PlaybackOptionsShelf.ChapterCaption(2, 151, hours: false));
        Assert.Equal("12 · 1:00:00", PlaybackOptionsShelf.ChapterCaption(11, 3600, hours: true));
    }

    [Fact]
    public void ChapterArtResolvesUnderTheServer()
    {
        var server = new Uri("https://media.example/base");
        Assert.Equal("https://media.example/base/api/chapters/1.jpg",
            PlaybackOptionsShelf.ChapterArt("/api/chapters/1.jpg", server)?.ToString());
        Assert.Equal("https://cdn.example/a.jpg", PlaybackOptionsShelf.ChapterArt("https://cdn.example/a.jpg", server)?.ToString());
        Assert.Null(PlaybackOptionsShelf.ChapterArt(" ", server));
        Assert.Null(PlaybackOptionsShelf.ChapterArt("file:///c/a.jpg", server));
    }

    [Fact]
    public void InfoFactsListWhatPlaysInOrder()
    {
        var plan = new PlaybackPlan
        {
            Delivery = "original_http",
            Source = new PlaybackSource { VideoCodec = "h264", AudioCodec = "ac3", AudioChannels = 6, Height = 2160 },
        };
        var facts = PlaybackOptionsInfo.Facts(plan, 634, "English");
        Assert.StartsWith("10:34 · 4K · Direct play", facts);
        Assert.EndsWith(" · H.264 · Dolby Digital · 5.1 · English subtitles", facts);
        Assert.DoesNotContain("subtitles", PlaybackOptionsInfo.Facts(plan, null, "Off"));
        Assert.StartsWith("4K", PlaybackOptionsInfo.Facts(plan, null, null));
    }
}
