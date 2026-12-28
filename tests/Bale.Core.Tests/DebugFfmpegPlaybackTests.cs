using Bale.Core.Detail;
using Bale.Core.Playback;
using Bale.Xbox.Services;
using static Bale.Core.Tests.FilmOpeningTestSupport;

namespace Bale.Core.Tests;

public class DebugFfmpegPlaybackTests
{
    [Fact]
    public void ToggleOnlyAcceptsPolicyDirectAndOffAndNeverPersistsThem()
    {
        var previous = DebugFfmpegPlayback.Mode;
        try
        {
            foreach (var mode in new[] { "off", "direct", "policy" })
            {
                Assert.True(DebugFfmpegPlayback.TrySet(mode));
                Assert.Equal(mode, DebugFfmpegPlayback.Mode);
            }
            foreach (var invalid in new string?[] { null, "", "Policy", "auto", "software", "system", " policy", "unknown" })
            {
                Assert.False(DebugFfmpegPlayback.TrySet(invalid));
                Assert.Equal("policy", DebugFfmpegPlayback.Mode);
            }
        }
        finally { DebugFfmpegPlayback.TrySet(previous); }
        var source = Read("DebugFfmpegPlayback.cs.txt");
        Assert.StartsWith("#if DEBUG_SERVER", source);
        Assert.Contains("private static string _mode = \"policy\"", source);
        Assert.Contains("Interlocked.Exchange", source);
        Assert.DoesNotContain("Settings", source);
        Assert.DoesNotContain("Storage", source);
        var server = Read("DebugServer.cs.txt");
        Assert.Contains("case (\"POST\", \"/ffmpeg\"):", server);
        Assert.Contains("DebugFfmpegPlayback.TrySet(ffmpegMode)", server);
    }

    [Fact]
    public void PolicyUsesMeasuredCapabilitiesAndOffWithdrawsEveryFfmpegDependency()
    {
        Assert.Same(ConsoleEvidence.Default, DebugFfmpegPlayback.Capabilities("policy"));
        Assert.Same(ConsoleEvidence.Default, DebugFfmpegPlayback.Capabilities("direct"));
        Assert.Same(new PlayPlanOptions(true, null, 0, Av1MaxHeight: 1080, FallbackClaims: true).Capabilities(), DebugFfmpegPlayback.Capabilities("policy"));
        var off = DebugFfmpegPlayback.Capabilities("off");
        Assert.DoesNotContain("av1", off.VideoCodecs);
        Assert.All(off.VideoDecode, decode => Assert.True(decode.Hardware));
        Assert.Equal(SoftwareDecodePolicy.SystemAudioCodecs, off.AudioDecodeCodecs);
        Assert.Empty(off.AudioPassthroughCodecs);
        var start = PlaybackStartBuilder.Build("file", "profile", "attempt", null, PlaybackSelection.Auto, off, PlaybackTestSupport.Identity);
        Assert.DoesNotContain(PlaybackProtocol.SoftwareVideoDecodeFeature, start.ClientFeatures);
        Assert.All(start.ClientPlaybackContext.Deliveries.Values, delivery =>
        {
            Assert.DoesNotContain("av1", delivery.VideoCodecs);
            Assert.DoesNotContain(delivery.AudioDecodeCodecs, SoftwareDecodePolicy.AudioCodecs.Contains);
        });
        Assert.Contains("av1", ConsoleEvidence.Default.VideoCodecs);
        Assert.Contains("dts", ConsoleEvidence.Default.AudioDecodeCodecs);
    }

    [Theory]
    [InlineData("policy")]
    [InlineData("off")]
    public void BothOverridesKeepTheRuntimeDisplay(string mode)
    {
        var detected = ConsoleEvidence.Default with { Hdr = new() { Hdr10 = true }, DisplayHdrEvidence = "exact" };
        var capabilities = DebugFfmpegPlayback.Capabilities(mode, detected);
        Assert.Same(detected.Hdr, capabilities.Hdr);
        Assert.Equal("exact", capabilities.DisplayHdrEvidence);
        Assert.Equal(mode == "policy", capabilities.VideoCodecs.Contains("av1"));
    }

    [Fact]
    public void TheAttemptCapturesTheOverrideBeforePlanningAndRecoveryKeepsTheFailedRoute()
    {
        var source = Read("PlayerPage.cs.txt");
        Assert.Contains("public string FfmpegMode { get; } = DebugFfmpegPlayback.Mode", source);
        Assert.Contains("var capabilities = await DetectClaimsAsync(attempt);", source);
        Assert.Contains("await PlaybackClaims.DetectAsync(", source);
        Assert.Contains("var capabilities = DisplayHdrOutput.DetectCapabilities(ConsoleEvidence.ForHardware(hardware, rav1g))", Read("PlaybackClaims.cs.txt"));
        Assert.Contains("capabilities = DebugFfmpegPlayback.Capabilities(attempt.FfmpegMode, capabilities)", source);
        Assert.Contains("public bool FfmpegEnabled => true", source);
        Assert.Contains("public bool FfmpegEnabled => FfmpegMode != \"off\"", source);
        Assert.Contains("public bool ForceFfmpeg => FfmpegMode == \"direct\"", source);
        // Release builds never force the FFmpeg demuxer.
        Assert.Contains("public bool ForceFfmpeg => false", source);
        Assert.Contains("var failedRoute = attempt.Media?.Route", source);
        Assert.Contains("AskForRecoveryAsync(position, failure, hresult, isDecoder, isNetwork, failedRoute, kept,", source);
        var recovery = source[source.IndexOf("var failedRoute =", StringComparison.Ordinal)..];
        Assert.True(recovery.IndexOf("var failedRoute =", StringComparison.Ordinal) < recovery.IndexOf("DisposeMount(attempt)", StringComparison.Ordinal));
    }

    [Fact]
    public void TheMountAsksRustWhatToOpenAndLeavesTheOpeningToTheFilm()
    {
        // The order of the opening and of the close: native/bale-core/src/film_order/tests. Which audio track plays:
        // native/bale-core/src/film_streams/tests.rs.
        var source = Read("PlayerPage.Media.cs.txt");
        Assert.DoesNotContain("FFmpegInteropX", source);
        Assert.DoesNotContain("AdaptiveMediaSource", source);
        Assert.DoesNotContain("ex.Message", source);
        Assert.Contains("media.Opens = media.Film.Ask(FilmQuestion(attempt, media.Transport, playerStart, paused), attempt.Request.Detail.Files);\n        media.Route = media.Opens.Route;", source);
        Assert.Contains("media.Film.Read(attempt.Play!, start);", source);
        Assert.Contains("media.Film.Open(request, place, size, attempt.Smoothness)", source);
    }

    [Fact]
    public void PlayerUsesTheCachedDolbyAnswerAndSharesTheRouteWithAudioReopens()
    {
        Assert.Contains("PlaybackClaims.RefreshVersionMatch();\n        DolbyOutputProbe.Start();", Read("App.cs.txt"));
        // Back in the app it is asked again (native/bale-app/src/coming_back.rs).
        Assert.Contains("case \"read_audio_output\":\n                DolbyOutputProbe.Refresh();", XboxSource.Read("Services/PagesWindow.Asks.cs"));
        var player = Read("PlayerPage.Media.cs.txt");
        var cached = player.IndexOf("var dolbyOutput = DolbyOutputProbe.LastAnswer;", StringComparison.Ordinal);
        var refresh = player.IndexOf("DolbyOutputProbe.Refresh();", StringComparison.Ordinal);
        var choose = player.IndexOf("Rav1gLibrary.Usable, dolbyOutput);", StringComparison.Ordinal);
        Assert.True(cached >= 0 && refresh > cached && choose > refresh);
        foreach (var (output, route) in new[] { (0, "0"), (1, "1"), (2, "2"), ((int?)null, "1") })
        {
            FilmOpeningQuestion Output(FilmOpeningQuestion film) => film with { Console = film.Console with { DolbyOutput = output } };
            Assert.Equal(route, Option(Open(change: Output), "bale_system_decoder_dolby"));
            Assert.Equal(route, Option(Open(new(), change: Output), "bale_system_decoder_dolby"));
            Assert.Equal("2", Option(Open(new(DolbyRoute: DolbyDecoderRoute.SystemForAtmos), change: Output), "bale_system_decoder_dolby"));
        }

        var probe = Read("DolbyOutputProbe.cs.txt");
        // One question at a time off the UI thread; a change meanwhile asks once more.
        Assert.Contains("if (Interlocked.Exchange(ref _state, 2) == 0) _ = Task.Run(Run);", probe);
        Assert.Contains("while (Interlocked.CompareExchange(ref _state, 0, 1) != 1);", probe);
        Assert.Contains("MediaDevice.DefaultAudioRenderDeviceChanged += (_, _) => Refresh();", probe);
        Assert.Contains("private static extern int bale_gpu_dolby_output();", probe);
    }

    [Fact]
    public void FfmpegStatsUseNativeCodecAndDecoderInfoAndRetainProcessCpuCounters()
    {
        var source = Read("PlayerPage.Stats.cs.txt");
        Assert.StartsWith("#if DEBUG_SERVER", source);
        // The official rows are read in every build (the Options panel's Stats tab); the overlay builds on them.
        var hud = Read("PlayerPage.HudStats.cs.txt");
        Assert.DoesNotContain("#if", hud);
        string[] official =
        [
            "if (media.HasSource) stats = ReadFilmStats(stats, media, media.Figures!)",
            "BackendDisplayName = \"Bale Engine\"",
            "BackendRoute = !media.IsForwardOnly ? \"Bale Direct\" : media.Transport.IsHls ? \"Bale HLS\" : \"Bale Progressive\"",
            // Named in Rust (native/bale-core/src/film_streams/tests.rs).
            "VideoDecoderName = video.Decoder", "AudioDecoderName = audio.Decoder",
            "bandwidth = media.Throughput.Sample(file.DownloadedBytes, file.DownloadTime)",
        ];
        foreach (var text in official) Assert.Contains(text, hud);
        // Nothing is named before the mount has its route: no Native Direct guess as a video starts.
        Assert.Contains("if (attempt?.Media?.Route is not { } route) return stats with { BackendDisplayName = null, BackendRoute = null };", hud);
        Assert.Contains("return stats with { BackendDisplayName = \"Bale Engine\", BackendRoute = route.UseFfmpeg ? null : stats.BackendRoute };", hud);
        Assert.DoesNotContain("ex.Message", hud);
        string[] required =
        [
            "var stats = RefreshHudStats(attempt);", "DebugProcessCpu.Read(out var failure)", "Stopwatch.GetElapsedTime(previous, now)",
            "DebugFfmpegPlaytest.CpuUsage(media.CpuTime, value, wall, Environment.ProcessorCount)", "SetStats(stats, processCpu, frames)", "(\"CPU\", processCpu)",
        ];
        foreach (var text in required) Assert.Contains(text, source);
        Assert.DoesNotContain("ex.Message", source);
    }

    private static string Read(string file) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, file));
}
