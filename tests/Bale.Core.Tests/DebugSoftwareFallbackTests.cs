using Bale.Core.Playback;
using Bale.Xbox.Services;
using FFmpegInteropX;
using static Bale.Core.Tests.FilmOpeningTestSupport;

namespace Bale.Core.Tests;

// The debug software fallback past the release envelope (ffmpeg-tune swfallback=on / decoder=software,
// docs/software-decode.md); SoftwareFallbackTests covers the release fallback itself. FfmpegSource logs through the
// shared stand-in, so this stays in the collection of the other log users.
[Collection("Player seek")]
public sealed class DebugSoftwareFallbackTests
{
    private static readonly DebugFfmpegInputTuning Fallback = new(SoftwareFallback: true);

    // The player's own decision for a file (versions and the attempt's claims), so the release fallback is real.
    private static PlaybackRouteDecision Route(string codec, string? profile, int depth, int width, int height, double fps = 30,
        string? pixelFormat = null, string range = "sdr", bool sdrOutput = false) =>
        SoftwareFallbackTests.Decide(SoftwareFallbackTests.File(codec, profile, depth, width, height, fps, pixelFormat, range), sdrOutput: sdrOutput);

    [Theory]
    // Outside the release envelope (1920x1080; 4:2:2 / 4:4:4 up to 30 fps): 4K H.264, 4:2:2 at 60 fps, 4K VP9 profile 1.
    [InlineData("h264", "high", 8, 3840, 2160, 30, "yuv420p")]
    [InlineData("h264", "high 10", 10, 3840, 2160, 24, "yuv420p10le")]
    [InlineData("h264", "high 4:2:2", 10, 1920, 1080, 60, "yuv422p10le")]
    [InlineData("hevc", "rext", 10, 1920, 1080, 60, "yuv422p10le")]
    [InlineData("vp9", "profile 1", 8, 3840, 2160, 30, "yuv444p")]
    public void OutsideTheReleaseEnvelopeOnlyTheSwitchDecodesInFfmpegSoftware(string codec, string profile, int depth, int width,
        int height, double fps, string pixelFormat)
    {
        var route = Route(codec, profile, depth, width, height, fps, pixelFormat);
        Assert.True(route.UseFfmpeg);
        Assert.True(route.SoftwareVideo);
        Assert.False(route.SoftwareFallback);
        Assert.False(route.ConsoleStage);

        // What the film is opened with then: native/bale-core/tests/fixtures/film-settings.json.
        Assert.False(new DebugFfmpegInputTuning().SoftwareFallbackAdmits(route));

        Assert.True(Fallback.SoftwareFallbackAdmits(route));
        var above1080p = width > 1920 || height > 1080;
        Assert.Equal(above1080p ? 500 : 1000, SoftwareDecodeTuning.BufferTimeMs(Fallback.SoftwareVideo(route.SoftwareVideo),
            width: route.VideoWidth, height: route.VideoHeight));

        // decoder=software forces FFmpeg software anyway, so it takes these routes too.
        var forced = new DebugFfmpegInputTuning(Decoder: DebugFfmpegDecoder.Software);
        Assert.True(forced.SoftwareFallbackAdmits(route));
        // auto and system ask for other decoders: still refused.
        foreach (var decoder in new[] { DebugFfmpegDecoder.Auto, DebugFfmpegDecoder.System })
            Assert.False(new DebugFfmpegInputTuning(Decoder: decoder).SoftwareFallbackAdmits(route));
    }

    [Fact]
    public void ThroughTheRoutesConsoleStageButDecoderSoftwareDropsIt()
    {
        // HDR HEVC RExt 4:2:2 at 60 fps on an SDR display: outside the envelope (4:2:2 up to 30 fps), and the route wants the
        // tone map, which takes software frames since wrapper bale.80 (phase B).
        var route = Route("hevc", "rext", 10, 1920, 1080, 60, "yuv422p10le", range: "hdr10", sdrOutput: true);
        Assert.True(route.SoftwareVideo);
        Assert.True(route.ConsoleToneMap);
        Assert.False(route.SoftwareFallback);
        Assert.True(Fallback.SoftwareFallbackAdmits(route));
        // decoder=software forces FFmpeg software and drops the stage, as on every route (a comparison mode).
        var forced = new DebugFfmpegInputTuning(Decoder: DebugFfmpegDecoder.Software);
        Assert.True(forced.SoftwareFallbackAdmits(route));
    }

    [Theory]
    [InlineData("vc1", "advanced", 8)]
    [InlineData("mpeg2video", "main", 8)]
    public void OnlyH264HevcAndVp9TakeTheFallback(string codec, string profile, int depth)
    {
        var route = Route(codec, profile, depth, 2560, 1440, 30, "yuv420p");
        Assert.True(route.SoftwareVideo);
        Assert.False(route.SoftwareFallback);
        Assert.False(Fallback.SoftwareFallbackAdmits(route));
        Assert.Equal(new[] { "h264", "hevc", "vp9" }, SoftwareDecodePolicy.SoftwareFallbackVideoCodecs);
    }

    [Theory]
    // Hardware routes, and the software-only codecs, configure exactly as without the switch.
    [InlineData("hevc", "main 10", 10, 3840, 2160)]
    [InlineData("h264", "high", 8, 1920, 1080)]
    [InlineData("vp9", "profile 2", 10, 3840, 2160)]
    [InlineData("av1", "main", 10, 1920, 1080)]
    [InlineData("mpeg4", "advanced simple profile", 8, 720, 480)]
    public void OtherRoutesAreUnchanged(string codec, string profile, int depth, int width, int height)
    {
        var route = Route(codec, profile, depth, width, height, 24, "yuv420p");
        Assert.False(Fallback.SoftwareFallbackAdmits(route));
        Assert.False(route.SoftwareFallback);
    }

    [Fact]
    public void TheSwitchNeverChangesClaims()
    {
        var device = SoftwareFallbackTests.Device with { OriginalDynamicRangeMappingSupported = true };
        Assert.Equal(device, Fallback.ToneMapCapabilities(device));
        // The release claims carry the bounded envelopes only (phases A and B); the switch is a play-url measurement aid and
        // never widens them, so the server never plans what only the switch would decode.
        Assert.All(device.VideoDecode.Where(decode => !decode.Hardware && SoftwareDecodePolicy.SoftwareFallbackVideoCodecs.Contains(decode.Codec)),
            decode => Assert.True(decode is { MaxWidth: 1920, MaxHeight: 1080, MaxBitrateKbps: null }
                or { Codec: "h264", MaxWidth: 3840, MaxHeight: 2160, MaxFrameRate: 30, MaxBitrateKbps: 50_000 }));
    }

    [Fact]
    public void ReleaseTakesOnlyTheBoundedFallbackAndPlayUrlExplainsTheRest()
    {
        var url = Read("PlayerPage.DebugUrl.cs.txt");
        Assert.StartsWith("#if DEBUG_SERVER", url);
        Assert.Contains("&& !media.Route.SoftwareFallback && !attempt.FfmpegTuning.SoftwareFallbackAdmits(media.Route))", url);
        Assert.Contains("outside Bale's software envelope", url);
        Assert.Contains("(debug: ffmpeg-tune swfallback=on)", url);
        Assert.Contains("if (attempt.FfmpegTuning.SoftwareFallbackAdmits(media.Route))", url);
        // The player decides every mount with the attempt's claims as they stand.
        var media = Read("PlayerPage.Media.cs.txt");
        Assert.Contains("asked.HasHdrOutput, attempt.HardwareDecode, asked.VideoDecode, attempt.SdrDownscaleDeclined,", media);
        // Phase B: software frames take the stage when the pinned wrapper and bale_gpu run it on them.
        Assert.True(Open(film: "h264 4k").Source!.Guard!.Stage!.SoftwareStage);
        Assert.Equal("The video codec cannot use the local fallback.",
            Open(film: "h264 4k", change: film => film with { Console = film.Console with { Wrapper = "2.1.0-bale.79" } }).Source!.Refused);
        // The switch is the captured per-attempt tuning, not a setting.
        Assert.Contains("public DebugFfmpegInputTuning FfmpegTuning { get; } = DebugFfmpegInputTuning.Current;", Read("PlayerPage.cs.txt"));
        Assert.Contains("swfallback=on|off|default", Read("DebugServer.cs.txt"));
        Assert.Contains("[swfallback=on|off|default]", Read("bale-debug.sh"));
        Assert.Contains("[threads=0..16|default]", Read("bale-debug.sh"));
    }

    private static FFmpegMediaSource Source(string codec, DecoderEngine engine)
    {
        var source = new FFmpegMediaSource();
        source.VideoStreams.Add(new() { CodecName = codec, DecoderEngine = engine });
        return source;
    }

    private static string Read(string file) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, file));
}
