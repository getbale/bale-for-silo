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
        Assert.Equal("4K", LayoutV2Editorial.Quality(new FileVersion { Resolution = "2160p" }));
        Assert.Equal("HD", LayoutV2Editorial.Quality(new FileVersion { VideoTracks = [new VideoTrack { Height = 1080 }] }));
        Assert.Null(LayoutV2Editorial.Quality(new FileVersion { Resolution = "480p" }));
        Assert.Null(LayoutV2Editorial.Quality(null));
        Assert.Equal("Directed by …", LayoutV2Editorial.Details("Directed by …", PlaybackSummaryValues.Empty));
    }

    [Fact]
    public void ResumeUsesRemainingTimeAndAnInRangeFraction()
    {
        Assert.Equal(new ResumePresentation("2 min left", 0.75), LayoutV2Editorial.Resume(240, 320));
        Assert.Equal(default, LayoutV2Editorial.Resume(10, null));
        Assert.Equal(default, LayoutV2Editorial.Resume(30, 20));
        Assert.Equal(default, LayoutV2Editorial.Resume(double.NaN, 30));
    }
}
