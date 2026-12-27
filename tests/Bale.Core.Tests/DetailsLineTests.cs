using Bale.Core.Detail;

namespace Bale.Core.Tests;

/// <summary>The line of a title's page is tested in native/bale-core/src/formatting/summary.rs.</summary>
public sealed class DetailsLineTests
{
    [Fact]
    public void LandingShowsTheCardsChannelsAndQualityButNoCodecSubtitlesOrLanguage()
    {
        Assert.Equal("Directed by X · 5.1 · HD", DetailsLine.Landing("Directed by X", "1080p", "5.1"));
        Assert.Equal("Directed by X · Stereo · 4K", DetailsLine.Landing("Directed by X", "2160p", "stereo"));
        Assert.Equal("Directed by X · 7.1", DetailsLine.Landing("Directed by X", "480p", "7.1"));
        Assert.Equal("Directed by X", DetailsLine.Landing("Directed by X", null, null));
        Assert.Equal(string.Empty, DetailsLine.Landing(null, null, "Atmos"));
        // Overlay resolution spellings Silo uses besides "2160p", and a bare channel count.
        Assert.Equal("Directed by X · 5.1 · 4K", DetailsLine.Landing("Directed by X", "4K", "5.1"));
        Assert.Equal("Directed by X · 5.1 · 4K", DetailsLine.Landing("Directed by X", "UHD", "5.1"));
        Assert.Equal("Directed by X · Stereo · HD", DetailsLine.Landing("Directed by X", "720p", "Stereo"));
    }
}
