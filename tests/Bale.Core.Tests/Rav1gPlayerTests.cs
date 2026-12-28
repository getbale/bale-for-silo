using Bale.Core.Playback;
using Bale.Xbox.Services;
using FFmpegInteropX;
using static Bale.Core.Tests.FilmOpeningTestSupport;

namespace Bale.Core.Tests;

[Collection("Player seek")]
public sealed class Rav1gPlayerTests
{
    private static PlaybackRouteDecision Route(string codec = "av1", bool software = true) =>
        new(UseFfmpeg: true, SoftwareVideo: software, VideoCodec: codec, AudioCodec: "opus", AudioOrdinal: null,
            VideoWidth: 3840, VideoHeight: 2160);

    private static Rav1gRouteDecision Decision(int? width = 1920, int? height = 1080, bool toneMap = true) =>
        new(true, 200, width, height, toneMap, new Av1SourceFacts(10, 2, 5, 1, null));

    [Fact]
    public void Rav1gRouteCapsTheOpenFallbackAndUsesDav1dCpuOutput()
    {
        var config = FfmpegSource.Configuration(Route(), new DebugFfmpegInputTuning(), Decision());
        Assert.Equal("1", config.FFmpegOptions["bale_av1_decoder"]);
        // Honoured only if the fork falls back to dav1d at open; ignored for a rav1g stream.
        Assert.Equal("1080", config.FFmpegOptions["bale_av1_fallback_max_height"]);
        Assert.Equal("3", config.FFmpegOptions["bale_film_grain_mode"]);
        Assert.DoesNotContain("bale_zero_copy", config.FFmpegOptions.Keys);
        Assert.DoesNotContain("bale_d3d11_upload", config.FFmpegOptions.Keys);
        Assert.Equal("1", config.FFmpegOptions["bale_tonemap"]);
        Assert.Equal("1920", config.FFmpegOptions["bale_tonemap_output_width"]);
        Assert.Equal("1080", config.FFmpegOptions["bale_tonemap_output_height"]);
        Assert.True(config.General.FastSeek);
        Assert.Equal(VideoDecoderMode.ForceFFmpegSoftwareDecoder, config.Video.VideoDecoderMode);
        var fits = FfmpegSource.Configuration(Route(), new DebugFfmpegInputTuning(), Decision(null, null, false));
        Assert.False(fits.FFmpegOptions.ContainsKey("bale_tonemap"));
        Assert.False(fits.FFmpegOptions.ContainsKey("bale_tonemap_output_width"));
    }

    [Fact]
    public void Rav1gRouteDecodesAFewFramesAheadAndTheTuneOverrideStillWins()
    {
        var decision = Decision() with { DecodeAheadFrames = 3 };
        Assert.Equal("3", FfmpegSource.Configuration(Route(), new DebugFfmpegInputTuning(), decision)
            .FFmpegOptions["bale_decode_ahead_frames"]);
        Assert.Equal("12", FfmpegSource.Configuration(Route(), new DebugFfmpegInputTuning(DecodeAheadFrames: 12), decision)
            .FFmpegOptions["bale_decode_ahead_frames"]);
        // dav1d keeps the software default (8 above 1080p), also when the switch decided dav1d.
        Assert.Equal("8", FfmpegSource.Configuration(Route()).FFmpegOptions["bale_decode_ahead_frames"]);
        Assert.Equal("8", FfmpegSource.Configuration(Route(), new DebugFfmpegInputTuning(), decision with { Rav1g = false })
            .FFmpegOptions["bale_decode_ahead_frames"]);
    }

    [Fact]
    public void SettingTheSwitchToRav1gStillPrewarmsOffTheUiThread()
    {
        var server = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "DebugServer.cs.txt"));
        var handler = server[server.IndexOf("case (\"POST\", \"/av1-decoder\"):", StringComparison.Ordinal)..];
        handler = handler[..handler.IndexOf("case (", 10, StringComparison.Ordinal)];
        Assert.Contains("if (DebugAv1DecoderSwitch.Mode == \"rav1g\") Rav1gPrewarm.Start();", handler);
        var prewarm = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "Rav1gPrewarm.cs.txt"));
        // The debug trigger asks at once on the thread pool, through the checks and log line the Detail page's request
        // shares (Rav1gReleaseTests), and marks the process's prewarm as asked.
        var start = prewarm[prewarm.IndexOf("#if DEBUG_SERVER\n    /// <summary>Debug <c>av1-decoder rav1g</c>", StringComparison.Ordinal)..];
        start = start[..start.IndexOf("#endif", StringComparison.Ordinal)];
        Assert.Contains("internal static void Start()", start);
        Assert.Contains("Interlocked.Exchange(ref _requested, 1);\n        _ = Task.Run(() => Request(null));", start);
        Assert.Contains("[DllImport(\"FFmpegInteropX.dll\", ExactSpelling = true)]\n    private static extern int bale_rav1g_prewarm();", prewarm);
        Assert.Contains("Rav1gPolicy.PrewarmSupported(FfmpegWrapperVersion.Value)", prewarm);
        Assert.Contains("catch (EntryPointNotFoundException)", prewarm);
        // Never at app start: the switch handler, a resting Home and the Detail page call it.
        Assert.DoesNotContain("Rav1gPrewarm", File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "App.cs.txt")));
    }

    [Fact]
    public void Dav1dAndNonAv1RoutesNeverSetTheForkKey()
    {
        Assert.False(FfmpegSource.Configuration(Route()).FFmpegOptions.ContainsKey("bale_av1_decoder"));
        Assert.False(FfmpegSource.Configuration(Route(), new DebugFfmpegInputTuning(), Decision() with { Rav1g = false })
            .FFmpegOptions.ContainsKey("bale_av1_decoder"));
        Assert.False(FfmpegSource.Configuration(Route("mpeg4"), new DebugFfmpegInputTuning(), Decision())
            .FFmpegOptions.ContainsKey("bale_av1_decoder"));
        // A debug system-decoder override is not a software route: rav1g would otherwise take AV1 before decoder choice.
        var system = new DebugFfmpegInputTuning(Decoder: DebugFfmpegDecoder.System);
        Assert.False(FfmpegSource.Configuration(Route(), system, Decision()).FFmpegOptions.ContainsKey("bale_av1_decoder"));
    }

    [Theory]
    [InlineData(2, "av1", true)] // FFmpegD3D11HardwareDecoder: rav1g's provider
    [InlineData(1, "av1", true)] // FFmpegSoftwareDecoder: the open's dav1d fallback
    [InlineData(0, "av1", false)] // SystemDecoder
    [InlineData(2, "hevc", false)]
    public void Rav1gRouteAcceptsRav1gOrItsDav1dFallback(int engine, string codec, bool allowed)
    {
        var source = new FFmpegMediaSource();
        source.VideoStreams.Add(new() { CodecName = codec, DecoderEngine = (DecoderEngine)engine });
        var error = Record.Exception(() => FfmpegSource.ValidateVideoDecoders(source, Route(), new DebugFfmpegInputTuning(), rav1g: true));
        if (allowed) Assert.Null(error);
        else Assert.IsType<InvalidDataException>(error);
        Assert.Throws<InvalidDataException>(() =>
            FfmpegSource.ValidateVideoDecoders(new FFmpegMediaSource(), Route(), new DebugFfmpegInputTuning(), rav1g: true));
    }

    [Fact]
    public void SwitchStartsOnRav1gAndRejectsOtherNames()
    {
        var previous = DebugAv1DecoderSwitch.Mode;
        Assert.Equal("rav1g", previous);
        try
        {
            Assert.True(DebugAv1DecoderSwitch.TrySet("rav1g"));
            Assert.Equal("rav1g", DebugAv1DecoderSwitch.Mode);
            Assert.False(DebugAv1DecoderSwitch.TrySet("libaom"));
            Assert.False(DebugAv1DecoderSwitch.TrySet(null));
            Assert.Equal("rav1g", DebugAv1DecoderSwitch.Mode);
            Assert.True(DebugAv1DecoderSwitch.TrySet("dav1d"));
        }
        finally { DebugAv1DecoderSwitch.TrySet(previous); }
    }

    [Fact]
    public void LogObserverKeepsThisStreamsFirstFallbackAndFailureAndTheProcessLoadLine()
    {
        DebugRav1gLog.Observe("Bale rav1g: loaded rav1g 0.4.0-alpha.1 (interface 1)\n");
        DebugRav1gLog.Reset();
        DebugRav1gLog.Observe("Bale rav1g: active 1920x1080 bits=10 slots=3 parse=1 threads=2 device=120.0 MiB");
        DebugRav1gLog.Observe("Bale rav1g: output 1920x1080 P010 direct hdr=0");
        DebugRav1gLog.Observe("Bale rav1g: stream failed (decode, hr=0x80042B23)");
        DebugRav1gLog.Observe("Bale rav1g: stream failed (drain, hr=0x80042B24)");
        DebugRav1gLog.Observe("Bale tone map: request ignored");
        DebugRav1gLog.Observe(null);
        var log = DebugRav1gLog.Snapshot();
        Assert.Equal("loaded rav1g 0.4.0-alpha.1 (interface 1)", log.Loaded);
        Assert.Equal("output 1920x1080 P010 direct hdr=0", log.Output);
        Assert.Equal("stream failed (decode, hr=0x80042B23)", log.Failed);
        Assert.Null(log.Fallback);
        DebugRav1gLog.Reset();
        Assert.Null(DebugRav1gLog.Snapshot().Failed);
        Assert.NotNull(DebugRav1gLog.Snapshot().Loaded);
    }

    [Fact]
    public void FailedRav1gMountRemountsThroughTheSharedSamePlanPath()
    {
        var page = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "PlayerPage.cs.txt"));
        Assert.Contains("Rav1gPolicy.RemountOnDav1d(failedMount.Rav1gRoute, failedMount.Rav1gActive,", page);
        Assert.Contains("attempt.Rav1gRemounted = true;\n            await RemountSamePlanAsync(attempt, position, \"player: rav1g failed; remounting the same plan on dav1d\");", page);
        Assert.Contains("attempt.SdrDownscaleDeclined = true;\n            await RemountSamePlanAsync(", page);
        Assert.Contains("keepsClaims, failedMount.Route.VideoHeight))", page);
        // The remount withdraws rav1g for the rest of the attempt, so its mount is dav1d's and a failure replans.
        var media = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "PlayerPage.Media.cs.txt"));
        Assert.Contains("attempt.Av1Decoder, attempt.Rav1gRemounted, attempt.SdrWhiteNits);", media);
        var withdrawn = Open(film: "av1 1080p", change: film => film with { Attempt = film.Attempt with { Rav1gWithdrawn = true } });
        Assert.False(withdrawn.Source!.Rav1g);
        Assert.Null(Option(withdrawn, "bale_av1_decoder"));
        Assert.Equal("1", Option(Open(film: "av1 1080p"), "bale_av1_decoder"));
        // In every build since 2026-11-26 (Rav1gReleaseTests checks the release source).
        Assert.Contains("Rav1gPolicy.RemountOnDav1d(failedMount.Rav1gRoute, failedMount.Rav1gActive,", Rav1gReleaseTests.Release("PlayerPage.cs.txt"));
    }
}
