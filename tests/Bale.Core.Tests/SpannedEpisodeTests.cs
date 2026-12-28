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
    }

    [Fact]
    public void ARowPlaysTheEpisodesFoldedIntoIt()
    {
        Assert.True(Season[1].Plays("e16"));
        Assert.False(Season[0].Plays("e16"));
    }

    [Fact]
    public void PlayLabelNamesTheRange()
    {
        var detail = new ItemDetail("series", "series", "Show", null, null, null, null, null, [], null, [], [], null, [], "series", "e15", null, null,
            new ItemFlags(false, false, false), []);
        Assert.Equal("Play S12E15–E16", PlayLabel.For(detail, Season[1]));
    }
}
