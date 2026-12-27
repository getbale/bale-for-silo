using Bale.Core.Api.Models;
using Bale.Core.Detail;
using Bale.Core.Playback;

namespace Bale.Core.Tests;

/// <summary>What is left in C# of the player's subtitles; the rest is native/bale-core/src/player_subtitles and its tests.</summary>
public class PlaybackSubtitlesTests
{
    private const string AssUrl = "/api/v2/stream/session/subtitles/3.ass?file_id=42";

    [Fact]
    public void TheMediaResolverStillRefusesSubtitleQueries() =>
        Assert.Null(PlaybackMediaUrl.Resolve(AssUrl, new Uri("https://silo.example.com")));

    /// <summary>The words of bale-cli's play-plan.</summary>
    [Fact]
    public void APlansSubtitleIsNamedByItsFileOrItsStream()
    {
        using var client = PlaybackTestSupport.CreateAt(new("https://silo.example.com"));
        var plan = PlaybackMediaTestSupport.Plan();
        Assert.Equal("none", client.Playback.DescribeSubtitles(plan));
        plan.Subtitle = new() { Mode = "render", Artifact = new() { Url = AssUrl, Format = "ass" } };
        Assert.Equal("ass", client.Playback.DescribeSubtitles(plan));
        plan.Subtitle = new() { Mode = "render", Embedded = new() { StreamIndex = 3 } };
        Assert.Equal("bitmap stream=3", client.Playback.DescribeSubtitles(plan));
    }

    [Fact]
    public void AutoKeepsRenderableEmbeddedPgsAndSelectsForcedPgsInTheAudioLanguage()
    {
        var files = TitleTestSupport.Files(new FileVersion
        {
            AudioTracks = [new() { Language = "en" }],
            SubtitleTracks =
            [
                new() { Codec = "srt", Language = "en", External = true },
                new() { Codec = "hdmv_pgs_subtitle", Language = "eng", External = false },
                new() { Codec = "hdmv_pgs_subtitle", Language = "eng", Forced = true },
            ],
        });
        Assert.Equal(1, Auto("always", showForced: false));
        Assert.Equal(2, Auto("auto", showForced: true));
        // Off.
        Assert.Equal(-1, Auto("auto", showForced: false));
        Assert.Equal(2, Auto("off", showForced: true));

        int? Auto(string mode, bool showForced) => files.Launch(new("en", new("en", mode, showForced), new([]))).SubtitleIndex;
    }
}
