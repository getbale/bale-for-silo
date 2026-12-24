using Bale.Core.Api.Models;
using Bale.Core.Detail;

namespace Bale.Core.Tests;

public sealed class LayoutV2EditorialTests
{
    [Fact]
    public void HeroMetadataPutsRatingAndGenresBeforeTheScore()
    {
        var facts = new HeroMetadata("PG", ["2024", "1h 30m"],
            [new DisplayRating("imdb", "IMDb", "7.6"), new DisplayRating("tmdb", "TMDB", "7.2"), new DisplayRating("rt_critic", "RT", "95%")],
            ["Movie", "Genre A", "Genre B"]);
        // The scores are boxes after the text (B.1 rating boxes), no longer "★ 7.2" in it.
        Assert.Equal("2024 · 1h 30m · PG · Genre A · Genre B", LayoutV2Editorial.Metadata(facts));
        Assert.Equal(["7.6", "7.2"], LayoutV2Editorial.RatingBoxes(facts).Select(box => box.Text));
        Assert.Equal("2024 · 1h 30m · PG · Genre A · Genre B · IMDb 7.6 · TMDB 7.2", LayoutV2Editorial.MetadataText(facts));
        Assert.Equal(string.Empty, LayoutV2Editorial.Metadata(null));
        Assert.Equal(string.Empty, LayoutV2Editorial.MetadataText(null));
        Assert.Empty(LayoutV2Editorial.RatingBoxes(null));
    }

    [Fact]
    public void QualityReportsHdAnd4KAndMissingPlaybackLeavesOnlyCredit()
    {
        Assert.Equal("4K", Line(new FileVersion { Resolution = "2160p" }));
        Assert.Equal("HD", Line(new FileVersion { VideoTracks = [new VideoTrack { Height = 1080 }] }));
        Assert.Equal(string.Empty, Line(new FileVersion { Resolution = "480p" }));
        // The credits have a line of their own.
        Assert.Equal(string.Empty, Line());

        static string Line(params FileVersion[] files)
        {
            using var page = FilmPage.Of(files);
            return page.Details();
        }
    }
}
