using Bale.Core.Api.Models;
using Bale.Core.Detail;
using Bale.Core.Native;

namespace Bale.Core.Tests;

public sealed class DetailsLineTests
{
    [Fact]
    public void DetailKeepsItsWordingAndOrderWhenEveryPartIsKnown()
    {
        Assert.Equal("Directed by X · Spanish 5.1 · Subtitles off · HD",
            DetailsLine.Format("Directed by X", "Spanish 5.1", "off", "HD"));
        Assert.Equal("English 5.1 · Subtitles Spanish · 4K", DetailsLine.Format(null, "English 5.1", "Spanish", "4K"));
    }

    [Fact]
    public void UnknownPartsAreLeftOutWithoutEmptySeparators()
    {
        Assert.Equal("Directed by X · 5.1 · HD", DetailsLine.Format("Directed by X", "5.1", null, "HD"));
        Assert.Equal("Directed by X", DetailsLine.Format("Directed by X", " ", " ", null));
        Assert.Equal("HD", DetailsLine.Format(null, null, null, "HD"));
        Assert.Equal(string.Empty, DetailsLine.Format(null, null, null, null));
    }

    [Fact]
    public void AudioIsLanguageThenChannelsAndAbsentWhenNeitherIsKnown()
    {
        Assert.Equal("Spanish 5.1", DetailsLine.Audio("Spanish", "5.1"));
        Assert.Equal("5.1", DetailsLine.Audio(null, "5.1"));
        Assert.Equal("Spanish", DetailsLine.Audio("Spanish", null));
        Assert.Null(DetailsLine.Audio(null, " "));
    }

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

    [Theory]
    [InlineData(2160L, "4K")]
    [InlineData(1080L, "HD")]
    [InlineData(720L, "HD")]
    [InlineData(719L, null)]
    [InlineData(0L, null)]
    public void QualityNamesHdFrom720LinesAnd4KFrom2160(long height, string? quality) =>
        Assert.Equal(quality, BaleCoreDetailLabels.Version(new FileVersion { VideoTracks = [new VideoTrack { Height = height }] }).Quality);
}
