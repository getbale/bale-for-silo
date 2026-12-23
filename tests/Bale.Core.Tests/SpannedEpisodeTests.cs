using Bale.Core.Detail;
using Bale.Core.Playback;

namespace Bale.Core.Tests;

public sealed class SpannedEpisodeTests
{
    private static EpisodeCard Row(string id, long number, long? end = null, params SpannedEpisodeInfo[] spanned) =>
        new(id, 12, number, $"Title {number}", null, null, null, null, null, false)
        {
            EpisodeNumberEnd = end,
            SpannedEpisodes = spanned,
        };

    private static readonly EpisodeCard[] Season =
    [
        Row("e14", 14),
        Row("e15", 15, 16, new SpannedEpisodeInfo("e16", 16, "Title 16", null)),
        Row("e17", 17),
    ];

    [Fact]
    public void CaptionAndCodeNameTheRangeWithTheFirstTitle()
    {
        Assert.Equal("S12E15–E16", Season[1].Code);
        Assert.Equal("S12E15–E16 · Title 15", Season[1].Caption);
        Assert.Equal(16, Season[1].LastEpisodeNumber);
        Assert.Equal(14, Season[0].LastEpisodeNumber);
    }

    [Fact]
    public void FoldedIdFindsTheRowThatPlaysIt()
    {
        Assert.Same(Season[1], DetailEpisodes.Playing(Season, "e16"));
        Assert.Same(Season[1], DetailEpisodes.Playing(Season, "e15"));
        Assert.Same(Season[2], DetailEpisodes.Playing(Season, "e17"));
        Assert.Null(DetailEpisodes.Playing(Season, "missing"));
        Assert.Null(DetailEpisodes.Playing(Season, null));
        Assert.True(Season[1].Plays("e16"));
        Assert.False(Season[0].Plays("e16"));
    }

    [Fact]
    public void UpNextAdvancesPastTheRangeEnd()
    {
        Assert.Equal("e17", PlaybackUpNext.NextAfter(Season, "e15", 15)!.ContentId);
        Assert.Equal("e17", PlaybackUpNext.NextAfter(Season, "e16", 16)!.ContentId);
        Assert.Equal("e15", PlaybackUpNext.NextAfter(Season, "e14", 14)!.ContentId);
        Assert.Null(PlaybackUpNext.NextAfter(Season, "e17", 17));
        // Unknown id falls back to the number.
        Assert.Equal("e17", PlaybackUpNext.NextAfter(Season, null, 16)!.ContentId);
    }

    [Fact]
    public async Task ReturnAfterARangeLandsPastItsEnd()
    {
        var next = await PlaybackUpNext.NextForReturnAsync(12, 15,
            () => Task.FromResult<IReadOnlyList<SeasonChoice>>([]),
            _ => Task.FromResult<IReadOnlyList<EpisodeCard>>(Season), "e15");
        Assert.Equal("e17", next!.ContentId);
    }

    [Fact]
    public void PlayLabelNamesTheRange()
    {
        var detail = new ItemDetail("series", "series", "Show", null, null, null, null, null, [], null, [], [], null, [], "series", "e15", null, null,
            new ItemFlags(false, false, false), []);
        Assert.Equal("Play S12E15–E16", PlayLabel.For(detail, Season[1]));
    }

    [Fact]
    public void PlayerEyebrowNamesTheRange()
    {
        var detail = new ItemDetail("e15", "episode", "Show", null, null, null, null, null, [], null, [], [], null, [], "series", "e15", null, null,
            new ItemFlags(false, false, false), []) { SeasonNumber = 12, EpisodeNumber = 15, EpisodeNumberEnd = 16 };
        Assert.Equal("SHOW · S12E15–E16", PlaybackControlsText.Eyebrow(detail));
    }

    [Fact]
    public void AnEpisodeStartedFromItsSeasonsListKeepsTheRange()
    {
        ItemDetail Started(string id, long number, string type = "episode") => DetailEpisodes.WithRange(
            new ItemDetail(id, type, "Show", null, null, null, null, null, [], null, [], [], null, [], "series", id, null, null,
                new ItemFlags(false, false, false), []) { SeasonNumber = 12, EpisodeNumber = number }, Season);
        Assert.Equal("SHOW · S12E15–E16", PlaybackControlsText.Eyebrow(Started("e15", 15)));
        // One number, a folded episode started by its own id, and one that isn't in the list keep their own number.
        Assert.Null(Started("e14", 14).EpisodeNumberEnd);
        Assert.Null(Started("e16", 16).EpisodeNumberEnd);
        Assert.Null(Started("e20", 20).EpisodeNumberEnd);
        Assert.Null(Started("e15", 15, "movie").EpisodeNumberEnd);
    }
}
