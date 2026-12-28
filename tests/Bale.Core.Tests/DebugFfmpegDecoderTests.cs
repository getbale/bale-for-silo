using Bale.Core.Native;
using Bale.Core.Playback;
using Bale.Xbox.Services;
using FFmpegInteropX;
using static Bale.Core.Tests.FilmOpeningTestSupport;

namespace Bale.Core.Tests;

// Shares the existing log stand-in with HDMI tests; do not interleave exact log assertions.
[Collection("Player seek")]
public sealed class DebugFfmpegDecoderTests
{
    private static PlaybackRouteDecision Route(string codec = "hevc") =>
        new(true, codec == "av1", codec, "aac", 0, 3840, 2160);

    [Theory]
    [InlineData("hevc")]
    [InlineData("av1")]
    public void AutoDoesNotBufferAsSoftwareVideoEvenOnASoftwareRoute(string codec)
    {
        var tuning = new DebugFfmpegInputTuning(DecodeAheadFrames: 32, Dav1dMaxFrameDelay: 4, DecodeThreadPriority: 2,
            FilmGrain: DebugFilmGrain.Off, DecoderUseMaxResolution: 1, DecoderMaxDpbCount: 3, Decoder: DebugFfmpegDecoder.Auto);
        var route = Route(codec);
        Assert.Null(SoftwareDecodeTuning.BufferTimeMs(tuning.SoftwareVideo(route.SoftwareVideo), width: route.VideoWidth, height: route.VideoHeight));
        Assert.Equal(750, SoftwareDecodeTuning.BufferTimeMs(tuning.SoftwareVideo(route.SoftwareVideo), 750));
    }

    [Fact]
    public void DiagnosticRefreshesTheActualEngineAndMssSubtypeAfterStarting()
    {
        var type = new DebugVideoMediaType("ffmpeg");
        type.Refresh(Figures(DecoderEngine.FFmpegD3D11HardwareDecoder, VideoDecoderMode.Automatic, null), hasStarted: false);
        Assert.Null(type.Sample); // The film gave no sample yet.
        type.Refresh(Figures(DecoderEngine.FFmpegD3D11HardwareDecoder, VideoDecoderMode.Automatic, "NV12"), hasStarted: false);
        Assert.Contains("decoderStatus=pending", type.Sample);
        // The wrapper's first decoded Main10 frame changes the live encoding properties.
        const string p010 = "{30313050-0000-0010-8000-00aa00389b71}";
        type.Refresh(Figures(DecoderEngine.FFmpegD3D11HardwareDecoder, VideoDecoderMode.Automatic, p010), hasStarted: true);
        Assert.Contains("subtype=P010 width=3840 height=2160", type.Sample);
        Assert.Contains("decoderMode=Automatic decoder=ffmpeg-d3d11 compressed=no hardwareStatus=Available decoderStatus=observed", type.Sample);
        // The wrapper changes DecoderEngine on software fallback; hardware status can stay Available.
        type.Refresh(Figures(DecoderEngine.FFmpegSoftwareDecoder, VideoDecoderMode.Automatic, p010), hasStarted: true);
        Assert.Contains("decoder=ffmpeg-software compressed=no", type.Sample);
        Assert.Contains("fallback=software", type.Sample);
        Assert.DoesNotContain("decoder=ffmpeg-d3d11", type.Sample);
    }

    [Fact]
    public void DiagnosticReportsCompressedSystemVideo()
    {
        var type = new DebugVideoMediaType("ffmpeg");
        type.Refresh(Figures(DecoderEngine.SystemDecoder, VideoDecoderMode.ForceSystemDecoder, "HEVC"), hasStarted: true);
        Assert.Contains("subtype=HEVC", type.Sample);
        Assert.Contains("decoder=system compressed=yes", type.Sample);
        Assert.DoesNotContain("fallback=software", type.Sample);
    }

    [Fact]
    public void TheTrackIsNamedOnceTheFilmHasOpened()
    {
        var type = new DebugVideoMediaType("hls");
        type.Opened(null);
        Assert.Equal("route=hls source=track unavailable (no selected video track)", type.Track);
        type.Opened(Figures(DecoderEngine.SystemDecoder, VideoDecoderMode.ForceSystemDecoder, null) with { TrackFormat = Format("H264") });
        Assert.StartsWith("route=hls source=track subtype=H264 width=3840 height=2160 ", type.Track);
    }

    [Theory]
    [InlineData("P010", "P010")]
    [InlineData("{30313050-0000-0010-8000-00aa00389b71}", "P010")]
    [InlineData("NV12", "NV12")]
    [InlineData("3231564e-0000-0010-8000-00aa00389b71", "NV12")]
    [InlineData("", "unset")]
    [InlineData("private diagnostic: suppressed", "unknown")]
    public void SubtypesReportMfNamesOrSanitizedGuids(string subtype, string expected)
    {
        var description = DebugVideoMediaType.Describe("ffmpeg", "mss", new(subtype, 0, 0, []));
        Assert.StartsWith($"route=ffmpeg source=mss subtype={expected} width=0 height=0 ", description);
    }

    [Fact]
    public void EffectiveSoftwareFlagAndLiveDecoderReachPlayerStatsAndWhere()
    {
        var media = Read("PlayerPage.Media.cs.txt");
        Assert.Contains("public bool SoftwareVideo => Opens?.Source?.SoftwareVideo == true;", Read("xbox-src/PlayerPage.Mount.cs"));
        Assert.True(Open(new(Decoder: DebugFfmpegDecoder.Software)).Source!.SoftwareVideo);
        Assert.False(Open(new(Decoder: DebugFfmpegDecoder.System), "av1 1080p").Source!.SoftwareVideo);
        Assert.True(Open(new(), "av1 1080p").Source!.SoftwareVideo);
        Assert.Contains("tuning.DecoderOverride, tuning.ToneMapOverride,", media);
        var stats = Read("PlayerPage.Stats.cs.txt");
        Assert.Contains("if (media.HasSource) media.VideoMediaType?.Refresh(media.Figures!, media.Started);", stats);
        Assert.Contains("if (_attempt is { } attempt) RefreshStats(attempt);", stats);
        Assert.Contains("(\"FFmpeg decoder override\", tuning?.DecoderOverride ?? \"unavailable\")", stats);
    }

    private static FilmFigures Figures(DecoderEngine engine, VideoDecoderMode mode, string? sample) =>
        new(new("hevc", "", (int)engine, (int)HardwareDecoderStatus.Available, 3840, 2160, 24), null, null, null, null)
        {
            DecoderMode = mode.ToString(), SampleFormat = sample is null ? null : Format(sample),
        };

    private static FilmFormat Format(string subtype) => new(subtype, 3840, 2160, []);

    private static string Read(string file) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, file));
}
