using Bale.Core.Playback;
using Bale.Xbox.Services;

namespace Bale.Core.Tests;

public class SoftwareDecodeTuningTests
{
    [Theory]
    [InlineData("original_http", "av1", "aac", false, true, true)]
    [InlineData("original_http", "mpeg4", "mp3", false, true, true)]
    [InlineData("progressive", "av1", "opus", false, true, true)]
    [InlineData("server_remux_progressive", "av1", "dts", false, true, true)]
    [InlineData("original_http", "hevc", "dts", false, true, false)]
    [InlineData("original_http", "h264", "truehd", false, true, false)]
    [InlineData("original_http", "hevc", "aac", false, true, false)]
    [InlineData("original_http", "av1", "aac", true, true, false)]
    [InlineData("original_http", "av1", "aac", false, false, false)]
    public void TheseRoutesDecodeInSoftwareAndAv1UsesDav1dGpuGrain(string delivery, string video, string audio,
        bool isHls, bool ffmpegEnabled, bool expected)
    {
        var route = FilmRoutes.Decide(PlaybackRoutePolicyTests.Plan(delivery, video, audio), isHls, ffmpegEnabled);
        Assert.Equal(expected, route.SoftwareVideo);
        // AV1 alone uses these constants; MPEG-4 output stays on the ordinary software provider.
        Assert.Equal(3, SoftwareDecodeTuning.FilmGrainMode);
    }

    [Theory]
    [InlineData(1280L, 720L, null)]
    [InlineData(1920L, 1080L, null)]
    [InlineData(3840L, 2160L, 6)]
    [InlineData(1921L, 1080L, 6)]
    [InlineData(1920L, 1081L, 6)]
    [InlineData(2560L, 1080L, 6)]
    [InlineData(null, null, null)]
    [InlineData(1920L, null, null)]
    [InlineData(null, 1080L, null)]
    [InlineData(3840L, null, 6)]
    [InlineData(null, 2160L, 6)]
    public void SoftwareVideoUsesReleaseDefaultsAndOnlyTrimsQueuesAbove1080p(long? width, long? height, int? delay) =>
        Assert.Equal(new SoftwareDecodeTuning(delay is null ? 16 : 8, delay), SoftwareDecodeTuning.ForVideo(true, width, height));

    [Theory]
    [InlineData("hevc", false)]
    [InlineData("h264", false)]
    [InlineData("vp9", false)]
    [InlineData("av1", true)]
    [InlineData("mpeg4", true)]
    public void OnlySoftwareVideoKeepsFastSeek(string video, bool fastSeek)
    {
        var plan = PlaybackRoutePolicyTests.Plan("original_http", video, "aac");
        plan.Source!.Width = 1920;
        plan.Source.Height = 1080;
        var route = FilmRoutes.Decide(plan, false);
        Assert.True(route.UseFfmpeg);
        Assert.Equal(fastSeek, route.SoftwareVideo);
        Assert.Equal(fastSeek, FilmOpeningTestSupport.Open(film: video switch { "av1" => "av1 1080p", "mpeg4" => "mpeg4", "vp9" => "vp9 4k", var codec => codec + " 1080p" }).Source!.Settings.FastSeek);
    }

    [Theory]
    [InlineData("hevc", "aac", true)]
    [InlineData("hevc", "dts", true)]
    [InlineData("h264", "truehd", true)]
    public void NativeAndFfmpegSystemVideoRoutesSetNoForkOptions(string video, string audio, bool useFfmpeg)
    {
        var plan = PlaybackRoutePolicyTests.Plan("original_http", video, audio);
        plan.Source!.Width = 3840;
        plan.Source.Height = 2160;
        var route = FilmRoutes.Decide(plan, false);
        Assert.Equal(useFfmpeg, route.UseFfmpeg);
        Assert.False(route.SoftwareVideo);
        Assert.Equal(new SoftwareDecodeTuning(), SoftwareDecodeTuning.ForVideo(route.SoftwareVideo, route.VideoWidth, route.VideoHeight));
    }
}
