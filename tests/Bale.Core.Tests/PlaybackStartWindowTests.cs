using Bale.Core.Playback;
using Bale.Xbox.Services;
using FFmpegInteropX;
using static Bale.Core.Tests.FilmOpeningTestSupport;

namespace Bale.Core.Tests;

/// <summary>Where a film opens: a resume on a keyframe near its place, anything else exactly there.</summary>
public sealed class PlaybackStartWindowTests
{
    [Fact]
    public void AResumeOpensFourToTwelveSecondsBeforeWhereTheViewerStopped()
    {
        var place = PlaybackStartPosition.ForStartRequest(null, 1500)!.Value;
        Assert.Equal(1493, place);
        Assert.Equal(new(1493, 1488, 1496), PlaybackStartWindow.Resume(place));
        Assert.Equal(new(3, 0, 6), PlaybackStartWindow.Resume(3));
        Assert.Equal(new(1493, 1493, 1493), PlaybackStartWindow.Exact(place));
    }

    [Theory]
    [InlineData(null, 1500.0, true)]
    // Not rewound: the first 30 s, and a film nobody has begun.
    [InlineData(null, 20.0, false)]
    [InlineData(null, null, false)]
    // Asked for: Start Over, and an exact place.
    [InlineData(0.0, 1500.0, false)]
    [InlineData(600.0, 1500.0, false)]
    public void OnlyARewoundResumeMayOpenBesideItsPlace(double? asked, double? saved, bool rewinds) =>
        Assert.Equal(rewinds, PlaybackStartPosition.Rewinds(asked, saved, PlaybackStartPosition.ForStartRequest(asked, saved)));

    [Theory]
    [InlineData("h264", "595000")]
    [InlineData("hevc", "595000")]
    // Software video lands on a keyframe wherever it goes: any before the place will do.
    [InlineData("av1", "1")]
    public void TheWrapperGetsThePlaceAndItsWindow(string video, string from)
    {
        var config = Configured(video);
        FfmpegSource.ApplyStart(config, PlaybackStartWindow.Resume(600));
        Assert.Equal("600000", config.FFmpegOptions["bale_start_ms"]);
        Assert.Equal(from, config.FFmpegOptions["bale_start_from_ms"]);
        Assert.Equal("603000", config.FFmpegOptions["bale_start_to_ms"]);
        Assert.False(config.FFmpegOptions.ContainsKey("bale_start_mode"));
    }

    [Fact]
    public void AnExactStartHasNoRoomOnEitherSide()
    {
        var config = Configured("h264");
        FfmpegSource.ApplyStart(config, PlaybackStartWindow.Exact(1493.0004));
        Assert.All(new[] { "bale_start_ms", "bale_start_from_ms", "bale_start_to_ms" }, key => Assert.Equal("1493000", config.FFmpegOptions[key]));
    }

    [Theory]
    [InlineData(null, true, null, true)]
    [InlineData("Window", true, null, true)]
    [InlineData("Exact", true, null, true)]
    [InlineData("Seek", false, "1", true)]
    [InlineData("Off", false, null, false)]
    public void TheDebugWaysEitherOpenThereOrLeaveItToTheEngine(string? way, bool opensThere, string? mode, bool asked)
    {
        var config = Configured("h264");
        FfmpegSource.ApplyStart(config, PlaybackStartWindow.Exact(600));
        Assert.Equal(opensThere, FfmpegSource.ApplyOpenAt(config, way is null ? null : Enum.Parse<DebugOpenAt>(way)));
        Assert.Equal(mode, config.FFmpegOptions.GetValueOrDefault("bale_start_mode"));
        foreach (var key in new[] { "bale_start_ms", "bale_start_from_ms", "bale_start_to_ms" })
            Assert.Equal(asked, config.FFmpegOptions.ContainsKey(key));
    }

    [Fact]
    public void AMountOpensAtItsStartAndNobodySeeksThereAgain()
    {
        var media = Page("PlayerPage.Media.cs");
        Assert.Contains("Start = StartWindow(attempt, playerStart),", media);
        // Paused, nothing plays its clock to the place: it is sought there.
        Assert.True(Open(change: at => at with { Place = 90 }).Source!.OpensAtStart);
        Assert.False(Open(change: at => at with { Place = 90, Paused = true }).Source!.OpensAtStart);
        Assert.False(Open(change: at => at with { Place = 0 }).Source!.OpensAtStart);
        Assert.False(Open(change: at => at with { Place = 90, Plan = Delivered(at.Plan, "server_remux_hls"), IsHls = true }).Source!.OpensAtStart);
        Assert.Contains("if (media.Progressive is null) media.OpensAtStart = plan.OpensAtStart;", media);
        Assert.Contains("start: media.OpensAtStart ? 0 : media.StartPosition, target: media.Opens.Engine.Code);", media);
        Assert.Contains("if (!media.OpensAtStart) sender.PlaybackSession.Position = TimeSpan.FromSeconds(media.StartPosition);", media);
        // The reader looks ahead to the end of the window: a keyframe at any place in it lies before.
        Assert.Contains("OlderReader(attempt), StartWindow(attempt, playerStart).To)", Page("PlayerPage.EarlyStream.cs"));
        Assert.Contains("attempt.ResumesAt = playerStart;", Page("PlayerPage.xaml.cs"));
    }

    private static MediaSourceConfig Configured(string video) =>
        FfmpegSource.Configuration(new(true, video == "av1", video, "aac", 0, 1920, 1080));

    private static string Page(string file) =>
        File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "xbox-src", file)).ReplaceLineEndings("\n");
}
