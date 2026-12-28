using Bale.Core.Api.Models;
using Bale.Core.Detail;
using Bale.Core.Playback;
using static Bale.Core.Tests.TitleTestSupport;

namespace Bale.Core.Tests;

public class HardwareDecodeClaimsTests
{
    // What a Series console's D3D11 video device reported (docs/player-plan.md, caps gpu).
    private static readonly HardwareDecodeLimits Series = new(
        H264: new(1920, 1080),
        HevcMain: new(7680, 4320), HevcMain10: new(7680, 4320),
        Vp9Profile0: new(3840, 2160), Vp9Profile2: new(3840, 2160));

    [Fact]
    public void ASeriesProbeClaimsEachHardwareCodecAtItsLargestReportedSize()
    {
        var claims = ConsoleEvidence.ForHardware(Series);
        // The probed hardware codecs first, then the software-only codecs FFmpeg decodes (owner, 2026-11-17). No
        // VC-1/MPEG-2 decoder here, and they have no software fallback, so they are not named (2026-11-24).
        Assert.Equal(SoftwareDecodePolicy.FfmpegVideoCodecs.Where(codec => codec is "h264" or "hevc" or "vp9"
            || SoftwareDecodePolicy.VideoCodecs.Contains(codec)).Order(), claims.VideoCodecs.Order());
        Assert.Equal(new[] { "h264", "hevc", "vp9", "av1" }, claims.VideoDecode.Select(decode => decode.Codec).Take(4));
        Assert.Equal(ConsoleEvidence.Default.Containers, claims.Containers);
        Assert.Contains("mov", claims.Containers);
        // Every software-only codec but AV1 has a software entry bounded only at 60 fps. The hardware codecs have only the
        // bounded fallback envelopes (phase A, SoftwareFallbackTests), never an entry the player would refuse.
        var fallbacks = claims.VideoDecode.Where(decode => !decode.Hardware && decode.Codec != "av1"
            && !SoftwareDecodePolicy.SoftwareFallbackVideoCodecs.Contains(decode.Codec)).ToArray();
        Assert.Equal(SoftwareDecodePolicy.VideoCodecs.Where(codec => codec != "av1").Order(), fallbacks.Select(decode => decode.Codec).Order());
        // 1080p, and the one 4K30 H.264 entry (phase B, 50 Mbps) that plays only through the stage.
        Assert.All(claims.VideoDecode.Where(decode => !decode.Hardware && SoftwareDecodePolicy.SoftwareFallbackVideoCodecs.Contains(decode.Codec)),
            decode => Assert.Equal(decode.MaxBitrateKbps is null ? (1920, 1080) : (3840, 2160), (decode.MaxWidth, decode.MaxHeight)));
        Assert.All(fallbacks, decode =>
        {
            Assert.Equal("FFmpeg", decode.DecoderName);
            Assert.Null(decode.MaxWidth);
            Assert.Null(decode.MaxHeight);
            Assert.Equal(60, decode.MaxFrameRate);
            Assert.Empty(decode.Profiles);
            Assert.Empty(decode.BitDepths);
        });

        var hardware = claims.VideoDecode.Where(decode => decode.Hardware).ToArray();
        Assert.Equal(new[] { ("h264", 1920, 1080), ("hevc", 7680, 4320), ("vp9", 3840, 2160) },
            hardware.Select(decode => (decode.Codec, decode.MaxWidth ?? 0, decode.MaxHeight ?? 0)));
        Assert.Equal(new[] { 8 }, hardware[0].BitDepths);
        Assert.Equal(new[] { 8, 10 }, hardware[1].BitDepths);
        Assert.Equal(new[] { 8, 10 }, hardware[2].BitDepths);
        Assert.All(hardware, decode =>
        {
            Assert.Equal("Media Foundation", decode.DecoderName);
            Assert.Equal(60, decode.MaxFrameRate);
            // silo-server's videoDecodeTakesSourceV3 reads a missing bitrate as no limit.
            Assert.Null(decode.MaxBitrateKbps);
            // Platform-attested hardware entries are matched without profile or level lists.
            Assert.Empty(decode.Profiles);
            Assert.Empty(decode.Levels);
        });

        // The measured software AV1 claim does not follow the hardware probe.
        var av1 = Assert.Single(claims.VideoDecode, decode => decode.Codec == "av1");
        Assert.Equal(("av1", 1920, 1080, 60.0), (av1.Codec, av1.MaxWidth ?? 0, av1.MaxHeight ?? 0, av1.MaxFrameRate ?? 0));
        Assert.Equal(ConsoleEvidence.Default.AudioDecodeCodecs, claims.AudioDecodeCodecs);
        Assert.Equal("platform_attested", claims.VideoEvidence);
    }

    [Fact]
    public void Rav1gsAv1EntryKeepsTheProbedHardwareClaims()
    {
        var claims = ConsoleEvidence.BuildVideoDecode(Series, rav1g: true);
        Assert.Equal(new[] { "h264", "hevc", "vp9", "av1", "av1" },
            claims.Where(decode => decode.Hardware || decode.Codec == "av1").Select(decode => decode.Codec));
        Assert.Equal(ConsoleEvidence.BuildVideoDecode(Series).Where(decode => decode.Hardware).Select(Shape),
            claims.Where(decode => decode.Hardware).Select(Shape));
        Assert.Equal(new[] { (1920, 1080, 60.0, (int?)null), (3840, 2160, 60.0, 40_000) }, claims.Where(decode => decode.Codec == "av1")
            .Select(decode => (decode.MaxWidth ?? 0, decode.MaxHeight ?? 0, decode.MaxFrameRate ?? 0, decode.MaxBitrateKbps)));
        // The production claims: the same with ForHardware.
        Assert.Equal(claims.Select(Shape), ConsoleEvidence.ForHardware(Series, rav1g: true).VideoDecode.Select(Shape));
        Assert.Equal(ConsoleEvidence.ForHardware(Series).VideoCodecs, ConsoleEvidence.ForHardware(Series, rav1g: true).VideoCodecs);
    }

    [Fact]
    public void AProbeWithoutVp9ClaimsOnlyTheVp9SoftwareEnvelope()
    {
        // Without the hardware decoder VP9 profiles 0/2 transcode; only the software fallback's profiles 1/3 (1080p30)
        // stay, which the software decoder plays whatever the probe found.
        var claims = ConsoleEvidence.ForHardware(Series with { Vp9Profile0 = null, Vp9Profile2 = null });
        Assert.Contains("vp9", claims.VideoCodecs);
        var vp9 = Assert.Single(claims.VideoDecode, decode => decode.Codec == "vp9");
        Assert.False(vp9.Hardware);
        Assert.Equal(new[] { "profile 1", "profile 3" }, vp9.Profiles);
        Assert.Equal((1920, 1080, 30.0), (vp9.MaxWidth, vp9.MaxHeight, vp9.MaxFrameRate));
        var start = PlaybackStartBuilder.Build("file", "profile", "attempt", null, PlaybackSelection.Auto, claims, PlaybackTestSupport.Identity);
        Assert.Contains("vp9", start.ClientCapabilities.CodecsVideo);
        // Without software video (Xbox One, ffmpeg off) nothing is left to decode it.
        Assert.DoesNotContain("vp9", SoftwareDecodePolicy.WithoutSoftwareVideo(claims).VideoCodecs);
    }

    [Fact]
    public void HevcMainAloneClaimsOnly8Bit()
    {
        var claims = ConsoleEvidence.ForHardware(new HardwareDecodeLimits(H264: new(1920, 1080), HevcMain: new(3840, 2160)));
        var hevc = Assert.Single(claims.VideoDecode, decode => decode.Codec == "hevc" && decode.Hardware);
        Assert.Equal(new[] { 8 }, hevc.BitDepths);
        Assert.Equal((3840, 2160), (hevc.MaxWidth, hevc.MaxHeight));

        // Main10 alone is the mirror case; a codec the probe did not report has no hardware entry.
        var ten = ConsoleEvidence.ForHardware(new HardwareDecodeLimits(HevcMain10: new(3840, 2160)));
        Assert.Equal(new[] { 10 }, Assert.Single(ten.VideoDecode, decode => decode.Codec == "hevc" && decode.Hardware).BitDepths);
        Assert.DoesNotContain(ten.VideoDecode, decode => decode.Codec == "h264" && decode.Hardware);
    }

    [Fact]
    public void DifferentSizesPerBitDepthBecomeOneEntryEachSoNeitherIsOverclaimed()
    {
        var claims = ConsoleEvidence.BuildVideoDecode(new HardwareDecodeLimits(
            HevcMain: new(3840, 2160), HevcMain10: new(7680, 4320), Vp9Profile0: new(3840, 2160), Vp9Profile2: new(1920, 1080)));
        Assert.Equal(new[]
        {
            ("hevc", "8", 3840, 2160), ("hevc", "10", 7680, 4320), ("vp9", "8", 3840, 2160), ("vp9", "10", 1920, 1080),
        }, claims.Where(decode => decode.Hardware).Select(Shape));
    }

    [Fact]
    public void APartialProbeKeepsWhatItMeasuredAndBaselinesOnlyTheMissingH264AndHevcDepths()
    {
        // HEVC Main10 and VP9 profile 2 measured; H.264, HEVC Main and VP9 profile 0 failed.
        var partial = new HardwareDecodeLimits(HevcMain10: new(7680, 4320), Vp9Profile2: new(3840, 2160)) { Partial = true };
        var claims = ConsoleEvidence.BuildVideoDecode(partial).Where(decode => decode.Hardware).ToArray();
        Assert.Contains(("hevc", "10", 7680, 4320), claims.Select(Shape));
        Assert.Contains(("vp9", "10", 3840, 2160), claims.Select(Shape));
        Assert.Contains(("h264", "8", 1920, 1080), claims.Select(Shape));
        Assert.Contains(("hevc", "8", 1920, 1080), claims.Select(Shape));
        Assert.DoesNotContain(claims, decode => decode.Codec == "vp9" && decode.BitDepths.Contains(8));
        Assert.DoesNotContain(claims, decode => decode.Codec is "vc1" or "mpeg2video");
        Assert.All(claims, decode => Assert.Null(decode.MaxBitrateKbps));

        // A complete probe that found no H.264 or HEVC Main is trusted as it is.
        var complete = ConsoleEvidence.BuildVideoDecode(partial with { Partial = false }).Where(decode => decode.Hardware).ToArray();
        Assert.DoesNotContain(complete, decode => decode.Codec == "h264");
        Assert.DoesNotContain(complete, decode => decode.Codec == "hevc" && decode.BitDepths.Contains(8));
    }

    [Fact]
    public void AFailedPcmMountWithdrawsEveryPcmSpellingOnReplan()
    {
        var start = PlaybackStartBuilder.Build("file", "profile", "attempt", null, PlaybackSelection.Auto,
            ConsoleEvidence.Default, PlaybackTestSupport.Identity);
        var plan = PlaybackRoutePolicyTests.Plan("original_http", "hevc", "pcm_s24le");
        var failure = new PlaybackFailureV3("decoder_failure", "open failed");
        var replan = PlaybackReplan.ForFailure(start, plan, "attempt", [], 1, 0, failure, FilmRoutes.Decide(plan, false));
        Assert.DoesNotContain(replan.ClientCapabilities.CodecsAudio, codec => codec.StartsWith("pcm", StringComparison.OrdinalIgnoreCase));
        Assert.All(replan.ClientPlaybackContext.Deliveries.Values,
            delivery => Assert.DoesNotContain(delivery.AudioDecodeCodecs, codec => codec.StartsWith("pcm", StringComparison.OrdinalIgnoreCase)));
        Assert.Contains("mp2", replan.ClientCapabilities.CodecsAudio);
    }

    [Fact]
    public void AFailedOrEmptyProbeFallsBackToTheFixed1080pBaseline()
    {
        Assert.Same(ConsoleEvidence.Default, ConsoleEvidence.ForHardware(null));
        Assert.Same(ConsoleEvidence.Default, ConsoleEvidence.ForHardware(new HardwareDecodeLimits()));
        foreach (var claims in new[] { ConsoleEvidence.BuildVideoDecode(null), ConsoleEvidence.BuildVideoDecode(new HardwareDecodeLimits()) })
        {
            Assert.Equal(new[] { ("h264", "8", 1920, 1080), ("hevc", "8,10", 1920, 1080) }, claims.Where(decode => decode.Hardware).Select(Shape));
            // No bitrate limit: a failed probe is no evidence of a lower one (owner decision 2026-11-10).
            Assert.All(claims.Where(decode => decode.Hardware), decode => Assert.Null(decode.MaxBitrateKbps));
        }
        Assert.Equal(SoftwareDecodePolicy.FfmpegVideoCodecs, ConsoleEvidence.Default.VideoCodecs);
        Assert.DoesNotContain(ConsoleEvidence.Default.VideoDecode, decode => decode.Codec == "vp9" && decode.Hardware);
    }

    [Fact]
    public void LegacyHardwareVideoIsClaimedAt8Bits()
    {
        // Which decoders count as these: native/bale-core/src/hardware.rs.
        var limits = new HardwareDecodeLimits(Vc1: new(1920, 1080), Mpeg2: new(1920, 1080));
        var claims = ConsoleEvidence.ForHardware(limits);
        // No H.264/HEVC/VP9 decoder reported: those are named only through their bounded software fallback.
        Assert.Equal(SoftwareDecodePolicy.FfmpegVideoCodecs.Where(codec => codec is "vc1" or "mpeg2video"
            || SoftwareDecodePolicy.VideoCodecs.Contains(codec) || SoftwareDecodePolicy.SoftwareFallbackVideoCodecs.Contains(codec)).Order(),
            claims.VideoCodecs.Order());
        Assert.All(claims.VideoDecode.Where(decode => decode.Codec is "h264" or "hevc" or "vp9"), decode => Assert.False(decode.Hardware));
        Assert.Equal(new[] { ("vc1", "8", 1920, 1080), ("mpeg2video", "8", 1920, 1080) },
            claims.VideoDecode.Where(decode => decode.Hardware).Select(Shape));
        Assert.DoesNotContain(ConsoleEvidence.Default.VideoDecode, decode => decode.Codec is "vc1" or "mpeg2video" && decode.Hardware);
    }

    [Theory]
    [InlineData("vc1")]
    [InlineData("mpeg2video")]
    public void LegacyHardwareVideoIsScopedToFfmpegReadRoutesAndWithdrawnOnFailure(string codec)
    {
        var limits = codec == "vc1" ? Series with { Vc1 = new(1920, 1080) } : Series with { Mpeg2 = new(1920, 1080) };
        var claims = ConsoleEvidence.ForHardware(limits);
        var decode = Assert.Single(claims.VideoDecode, entry => entry.Codec == codec && entry.Hardware);
        Assert.Equal(new[] { 8 }, decode.BitDepths);
        Assert.Equal((1920, 1080), (decode.MaxWidth, decode.MaxHeight));
        var start = PlaybackStartBuilder.Build("file", "profile", "attempt", null, PlaybackSelection.Auto, claims, PlaybackTestSupport.Identity);
        Assert.Contains(codec, start.ClientPlaybackContext.Deliveries["original_http"].VideoCodecs);
        Assert.Contains(codec, start.ClientPlaybackContext.Deliveries["progressive"].VideoCodecs);
        Assert.Contains(codec, start.ClientPlaybackContext.Deliveries["hls"].VideoCodecs);
        Assert.DoesNotContain(codec, SoftwareDecodePolicy.WithoutFallbacks(claims).VideoCodecs);
        Assert.Contains(codec, SoftwareDecodePolicy.WithoutSoftwareVideo(claims).VideoCodecs);

        var plan = PlaybackRoutePolicyTests.Plan("original_http", codec, "aac");
        var failure = new PlaybackFailureV3("decoder_failure", "open failed");
        var replan = PlaybackReplan.ForFailure(start, plan, "attempt", [], 1, 0, failure, FilmRoutes.Decide(plan, false));
        Assert.DoesNotContain(codec, replan.ClientCapabilities.CodecsVideo);
        Assert.DoesNotContain(replan.ClientCapabilities.VideoDecode, entry => entry.Codec == codec);
        Assert.All(replan.ClientPlaybackContext.Deliveries.Values, delivery => Assert.DoesNotContain(codec, delivery.VideoCodecs));
        Assert.Contains("hevc", replan.ClientCapabilities.CodecsVideo);
        Assert.Contains(codec, start.ClientCapabilities.CodecsVideo);
    }

    [Fact]
    public void ASeriesConsolePicksThe4KHevcVersionOnA4KDisplayAndThe1080pOneOnA1080pDisplay()
    {
        var claims = ConsoleEvidence.ForHardware(Series).VideoDecode;
        var hevc = new[] { Version("4k", "hevc", 3840, 2160, 10), Version("1080", "hevc", 1920, 1080, 10) };
        Assert.Equal("4k", AutosFile(hevc, new(2160, claims)));
        Assert.Equal("1080", AutosFile(hevc, new(1080, claims)));
        // The fixed baseline stops at 1080p, so a failed probe keeps the 1080p file on a 4K display.
        Assert.Equal("1080", AutosFile(hevc, new(2160, ConsoleEvidence.Default.VideoDecode)));

        // H.264 hardware decode reports 1080p only, so its 4K file is still not the direct pick.
        var h264 = new[] { Version("4k", "h264", 3840, 2160, 8), Version("1080", "h264", 1920, 1080, 8) };
        Assert.Equal("1080", AutosFile(h264, new(2160, claims)));
        var vp9 = new[] { Version("4k", "vp9", 3840, 2160, 10), Version("1080", "vp9", 1920, 1080, 8) };
        Assert.Equal("4k", AutosFile(vp9, new(2160, claims)));
        Assert.Equal("1080", AutosFile(vp9, new(1080, claims)));
    }

    [Fact]
    public void Vp9IsOfferedWhereFfmpegReadsAndEveryFfmpegLessPathWithdrawsIt()
    {
        var claims = ConsoleEvidence.ForHardware(Series);
        var start = PlaybackStartBuilder.Build("file", "profile", "attempt", null, PlaybackSelection.Auto, claims, PlaybackTestSupport.Identity);
        Assert.Contains("vp9", start.ClientCapabilities.CodecsVideo);
        Assert.Contains("vp9", start.ClientPlaybackContext.Deliveries["original_http"].VideoCodecs);
        // FFmpeg reads the progressive remux and HLS too (owner, 2026-11-16).
        Assert.Contains("vp9", start.ClientPlaybackContext.Deliveries["progressive"].VideoCodecs);
        Assert.Contains("vp9", start.ClientPlaybackContext.Deliveries["hls"].VideoCodecs);
        // Windows' AdaptiveMediaSource has no FFmpeg demuxer: with it, HLS never carries VP9.
        var windowsHls = PlaybackStartBuilder.Build("file", "profile", "attempt", null, PlaybackSelection.Auto,
            claims with { HlsFfmpegSupported = false }, PlaybackTestSupport.Identity);
        Assert.Equal(new[] { "h264", "hevc" }, windowsHls.ClientPlaybackContext.Deliveries["hls"].VideoCodecs);

        // Debug "ffmpeg off" has no demuxer either.
        var off = SoftwareDecodePolicy.WithoutFallbacks(claims);
        Assert.Equal(new[] { "h264", "hevc" }, off.VideoCodecs);
        Assert.Equal(new[] { "h264", "hevc" }, off.VideoDecode.Select(decode => decode.Codec));
        // Xbox One keeps hardware VP9 when its probe reports it; only software AV1 goes.
        Assert.Equal(new[] { "h264", "hevc", "vp9" }, SoftwareDecodePolicy.WithoutSoftwareVideo(claims).VideoCodecs);
    }

    [Theory]
    [InlineData("vp9", "mkv")]
    [InlineData("vp9", "webm")]
    [InlineData("vp9", "mp4")]
    [InlineData("vc1", "mkv")]
    [InlineData("vc1", "mp4")]
    [InlineData("mpeg2video", "mkv")]
    [InlineData("mpeg2video", "mp4")]
    public void DemuxedHardwareVideoAlwaysUsesTheFfmpegDemuxerWithTheSystemDecoder(string codec, string container)
    {
        var plan = PlaybackRoutePolicyTests.Plan("original_http", codec, "aac");
        plan.Source!.Container = container;
        var route = FilmRoutes.Decide(plan, false);
        Assert.True(route.UseFfmpeg);
        Assert.False(route.SoftwareVideo);
        Assert.Equal(codec, route.VideoCodec);
        // These codecs must use the system decoder; software and FFmpeg D3D11 are refused.
        Assert.DoesNotContain(codec, SoftwareDecodePolicy.VideoCodecs);
        // With FFmpeg off the route is Windows' own source, which is why "off" withdraws the claim.
        Assert.False(FilmRoutes.Decide(plan, false, ffmpegEnabled: false).UseFfmpeg);
    }

    [Fact]
    public void AFailedVp9RouteWithdrawsVp9OnTheSingleReplanButAFailedHevcRouteKeepsHevc()
    {
        var start = PlaybackStartBuilder.Build("file", "profile", "attempt", null, PlaybackSelection.Auto,
            ConsoleEvidence.ForHardware(Series), PlaybackTestSupport.Identity);
        var failure = new PlaybackFailureV3("decoder_failure", "open failed");

        var vp9 = PlaybackRoutePolicyTests.Plan("original_http", "vp9", "opus");
        var request = PlaybackReplan.ForFailure(start, vp9, "attempt", [], 1, 0, failure, FilmRoutes.Decide(vp9, false));
        Assert.Equal(start.ClientCapabilities.CodecsVideo.Where(codec => codec != "vp9").Order(), request.ClientCapabilities.CodecsVideo.Order());
        Assert.DoesNotContain(request.ClientCapabilities.VideoDecode, decode => decode.Codec == "vp9");
        Assert.All(request.ClientPlaybackContext.Deliveries.Values, delivery => Assert.DoesNotContain("vp9", delivery.VideoCodecs));
        Assert.DoesNotContain("opus", request.ClientCapabilities.CodecsAudio);
        Assert.Contains(PlaybackProtocol.SoftwareVideoDecodeFeature, request.ClientFeatures);

        // HEVC also plays through Windows' own sources, so an FFmpeg audio-fallback failure keeps it.
        var hevc = PlaybackRoutePolicyTests.Plan("original_http", "hevc", "dts");
        request = PlaybackReplan.ForFailure(start, hevc, "attempt", [], 1, 0, failure, FilmRoutes.Decide(hevc, false));
        Assert.Equal(start.ClientCapabilities.CodecsVideo.Order(), request.ClientCapabilities.CodecsVideo.Order());
        Assert.DoesNotContain("dts", request.ClientCapabilities.CodecsAudio);
        // The admitted request stays as it was for Retry.
        Assert.Contains("vp9", start.ClientCapabilities.CodecsVideo);
    }

    [Fact]
    public void DemuxedSystemCodecsDoNotExpandTheSoftwareAllowlist()
    {
        Assert.Equal(new[] { "h264", "hevc", "vp9", "vc1", "mpeg2video" }, SoftwareDecodePolicy.SystemVideoCodecs);
        Assert.Equal(new[] { "vp9", "vc1", "mpeg2video" }, SoftwareDecodePolicy.DemuxedVideoCodecs);
        Assert.DoesNotContain(SoftwareDecodePolicy.VideoCodecs, SoftwareDecodePolicy.SystemVideoCodecs.Contains);
        Assert.All(SoftwareDecodePolicy.SystemVideoCodecs, codec => Assert.Contains(codec, SoftwareDecodePolicy.FfmpegVideoCodecs));
        Assert.Equal(SoftwareDecodePolicy.FfmpegVideoCodecs.Except(SoftwareDecodePolicy.SystemVideoCodecs).Order(),
            SoftwareDecodePolicy.VideoCodecs.Order());
    }

    [Theory]
    [InlineData("h264 1080p")]
    [InlineData("hevc 1080p")]
    [InlineData("vp9 4k")]
    public void FfmpegHandsEverySystemCodecToTheSystemDecoder(string film) =>
        Assert.Equal("system", FilmOpeningTestSupport.Open(film: film, change: on => on with { Display = (3840, 2160) }).Source!.Settings.Decoder);

    private static (string Codec, string Depths, int Width, int Height) Shape(VideoDecodeCapability decode) =>
        (decode.Codec, string.Join(',', decode.BitDepths), decode.MaxWidth ?? 0, decode.MaxHeight ?? 0);

    private static FileVersion Version(string id, string codec, int width, int height, long bitDepth) => new()
    {
        FileId = id,
        Resolution = width > 1920 ? "2160p" : "1080p",
        CodecVideo = codec,
        VideoTracks = [new VideoTrack { Codec = codec, Width = width, Height = height, BitDepth = bitDepth, FrameRate = "24000/1001" }],
    };

    private static string Read(string file) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, file));
}
