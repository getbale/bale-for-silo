using Bale.Core.Api.Models;
using Bale.Core.Detail;

namespace Bale.Core.Tests;

public sealed class DetailsLineTests
{
    private static readonly AudioTrack Spanish51 = new() { Language = "es", Channels = 6 };

    [Fact]
    public void DetailKeepsItsWordingAndOrderWhenEveryPartIsKnown()
    {
        Assert.Equal("Spanish 5.1 · Subtitles off · HD", Line(new() { Resolution = "1080p", AudioTracks = [Spanish51] }));
        Assert.Equal("English 5.1 · Subtitles Spanish · 4K", Line(new()
        {
            Resolution = "2160p", AudioTracks = [new() { Language = "en", Channels = 6 }], SubtitleTracks = [new() { Language = "es", Codec = "srt" }],
        }));
    }

    [Fact]
    public void UnknownPartsAreLeftOutWithoutEmptySeparators()
    {
        // Neither track has a language.
        FileVersion file = new() { Resolution = "1080p", AudioTracks = [new() { Channels = 6 }], SubtitleTracks = [new() { Codec = "srt" }] };
        Assert.Equal("5.1 · HD", Line(file, subtitles: 0));
        // The viewer's settings, which the tracks go by, are still to be read.
        Assert.Equal("HD", Line(file, isViewerKnown: false));
        file.Resolution = " ";
        Assert.Equal("5.1", Line(file, subtitles: 0));
        Assert.Equal(string.Empty, Line(file, isViewerKnown: false));
    }

    [Fact]
    public void AudioIsLanguageThenChannelsAndAbsentWhenNeitherIsKnown()
    {
        Assert.Equal("Spanish 5.1 · Subtitles off", Line(new() { AudioTracks = [Spanish51] }));
        Assert.Equal("5.1 · Subtitles off", Line(new() { AudioTracks = [new() { Channels = 6 }] }));
        Assert.Equal("Spanish · Subtitles off", Line(new() { AudioTracks = [new() { Language = "es" }] }));
        Assert.Equal("Subtitles off", Line(new() { AudioTracks = [new() { Layout = " " }] }));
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
    [InlineData(719L, "")]
    [InlineData(0L, "")]
    public void QualityNamesHdFrom720LinesAnd4KFrom2160(long height, string quality) =>
        Assert.Equal(quality, Line(new() { VideoTracks = [new VideoTrack { Height = height }] }, isViewerKnown: false));

    /// <summary>The line of a film that has this file, for a viewer who always wants Spanish subtitles.</summary>
    /// <param name="subtitles">The track picked; null: Auto's.</param>
    private static string Line(FileVersion file, bool isViewerKnown = true, int? subtitles = null)
    {
        using var page = FilmPage.Of(file);
        if (isViewerKnown) page.GoBy(new("en", new("es", "always"), new(["aac"])));
        if (subtitles is not null) page.PickTrack(PlaybackSelectorKind.Subtitles, subtitles);
        return page.Details();
    }
}
