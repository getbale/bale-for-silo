using Bale.Core.Api.Models;
using Bale.Core.Detail;
using Bale.Core.Playback;
using Bale.Core.Settings;
using Bale.Xbox.Services;
using FFmpegInteropX;
using static Bale.Core.Tests.SoftwareFallbackTests;

namespace Bale.Core.Tests;

[Collection("Player seek")]
public sealed class HardwareDecodingTests
{
    private static DeviceCapabilities Preferred => SoftwareDecodePolicy.ForHardwarePreference(Device, true);

    private static PlaybackRouteDecision Route((PlaybackPlan Plan, FileVersion[] Versions) file, bool enabled = true,
        DeviceCapabilities? device = null, bool sdr = false, bool stage = true, bool ffmpeg = true,
        bool hls = true, (int Width, int Height)? display = null) =>
        PlaybackRoutePolicy.Decide(file.Plan, false, ffmpegEnabled: ffmpeg, sdrOutput: sdr, files: TitleTestSupport.Files(file.Versions),
            hlsThroughFfmpeg: hls, hardwareDecode: Device.VideoDecode, softwareDecode: (device ?? Preferred).VideoDecode,
            softwareStage: stage, hardwareOnlyAbove1080p: enabled, display: display, sdrDownscale: stage);

    /// <summary>How it is stored: native/bale-core/src/app_storage/tests/device.rs.</summary>
    [Fact]
    public void LocalPreferenceIsOnUnlessItIsFourKOnly()
    {
        Assert.Equal(HardwareDecoding.On, StoredSettings.HardwareDecodingMode);
        StoredSettings.HardwareDecodingMode = HardwareDecoding.Above1080p;
        Assert.Equal(HardwareDecoding.Above1080p, StoredSettings.HardwareDecodingMode);
        StoredSettings.HardwareDecodingMode = "invalid";
        Assert.Equal(HardwareDecoding.On, StoredSettings.HardwareDecodingMode);
    }

    [Fact]
    public void ClaimsAddOnlyBoundedSoftwareAndKeepHardwareAndAv1()
    {
        Assert.Same(Device, SoftwareDecodePolicy.ForHardwarePreference(Device, false));
        var extra = Preferred.VideoDecode.Skip(Device.VideoDecode.Count).ToArray();
        Assert.Equal(new[] { "h264", "hevc", "vp9" }, extra.Select(entry => entry.Codec));
        Assert.All(extra, entry =>
        {
            Assert.Equal((1920, 1080, 60.0), (entry.MaxWidth, entry.MaxHeight, entry.MaxFrameRate));
            Assert.False(entry.Hardware);
            Assert.Equal("FFmpeg", entry.DecoderName);
            Assert.NotEmpty(entry.Profiles);
            Assert.NotEmpty(entry.BitDepths);
        });
        Assert.Equal(Device.VideoDecode, Preferred.VideoDecode.Take(Device.VideoDecode.Count));
        Assert.DoesNotContain(SoftwareDecodePolicy.ForSoftwareVideo(Preferred, false).VideoDecode, entry => !entry.Hardware);
        Assert.DoesNotContain(SoftwareDecodePolicy.WithoutFallbacks(Preferred).VideoDecode, entry => !entry.Hardware);
        var start = PlaybackStartBuilder.Build("file", "profile", "attempt", null, PlaybackSelection.Auto,
            Preferred, PlaybackTestSupport.Identity);
        foreach (var expected in extra)
            Assert.Contains(start.ClientCapabilities.VideoDecode, entry => entry.Codec == expected.Codec && !entry.Hardware
                && entry.MaxWidth == 1920 && entry.MaxHeight == 1080 && entry.MaxFrameRate == 60
                && entry.Profiles.SequenceEqual(expected.Profiles) && entry.BitDepths.SequenceEqual(expected.BitDepths));
    }

    [Theory]
    [InlineData("h264", "high", 8)]
    [InlineData("h264", "baseline", 8)]
    [InlineData("hevc", "main", 8)]
    [InlineData("hevc", "main 10", 10)]
    [InlineData("vp9", "profile 0", 8)]
    [InlineData("vp9", "profile 2", 10)]
    public void OrdinaryHardwareCodecsUseSoftwareOnlyWhenEnabled(string codec, string profile, int depth)
    {
        var file = File(codec, profile, depth, 1920, 1080, 60, depth == 8 ? "yuv420p" : "yuv420p10le");
        Assert.False(Route(file, enabled: false).SoftwareVideo);
        var route = Route(file);
        Assert.True(route.SoftwareVideo);
        Assert.True(route.SoftwarePreferred);
        Assert.True(route.SoftwareFallback);
    }

    [Theory]
    [InlineData(1280, 720, true)]
    [InlineData(1920, 1080, true)]
    [InlineData(1920, 1081, false)]
    [InlineData(3840, 1080, false)] // Height selects the preference, but the software envelope also caps width.
    [InlineData(2560, 1440, false)]
    [InlineData(3840, 2160, false)]
    [InlineData(0, 1080, false)]
    [InlineData(1920, 0, false)]
    public void HeightAndTheExistingSizeEnvelopeBoundThePreference(int width, int height, bool software)
    {
        var route = Route(File("hevc", "main 10", 10, width, height, 24, "yuv420p10le"));
        Assert.Equal(software, route.SoftwarePreferred);
        Assert.Equal(software, route.SoftwareVideo);
    }

    [Theory]
    [InlineData(60.0, true)]
    [InlineData(120.0, false)]
    [InlineData(null, false)]
    public void UnsupportedOrUnknownRatesKeepHardware(double? fps, bool software)
    {
        var route = Route(File("hevc", "main 10", 10, 1920, 1080, fps, "yuv420p10le"));
        Assert.Equal(software, route.SoftwareVideo);
    }

    [Theory]
    [InlineData("av1", "main", 10)]
    [InlineData("mpeg4", "simple profile", 8)]
    [InlineData("vp8", null, 8)]
    [InlineData("prores", null, 10)]
    [InlineData("vc1", "advanced", 8)]
    [InlineData("mpeg2video", "main", 8)]
    [InlineData("unknown", null, 8)]
    public void OtherCodecsKeepTheirExistingRoutes(string codec, string? profile, int depth)
    {
        var file = File(codec, profile, depth, 1920, 1080, 24, null);
        Assert.Equal(Route(file, enabled: false), Route(file));
    }

    [Theory]
    [InlineData("h264", "high 10", 10, "yuv420p10le", 60)]
    [InlineData("h264", "high 4:2:2", 10, "yuv422p10le", 30)]
    [InlineData("hevc", "rext", 12, "yuv420p12le", 60)]
    [InlineData("hevc", "rext", 10, "yuv422p10le", 30)]
    [InlineData("vp9", "profile 1", 8, "yuv444p", 30)]
    public void ExistingFallbackProfilesStayInsideTheirEnvelopes(string codec, string profile, int depth, string pixels, double fps)
    {
        var file = File(codec, profile, depth, 1920, 1080, fps, pixels);
        Assert.True(Route(file).SoftwarePreferred);
        Assert.True(Route(file).SoftwareFallback);
        file.Versions[0].VideoTracks![0].FrameRate = "120";
        Assert.False(Route(file).SoftwarePreferred);
        Assert.False(Route(file).SoftwareFallback); // The existing unsupported-profile failure still replans.
    }

    [Theory]
    [InlineData("hdr10", false)]
    [InlineData("hdr10", true)]
    [InlineData("hlg", false)]
    [InlineData("hlg", true)]
    public void HdrKeepsTheExistingToneMapAndOutputPath(string range, bool sdr)
    {
        var file = File("hevc", "main 10", 10, 1920, 1080, 60, "yuv420p10le", range);
        var route = Route(file, sdr: sdr);
        Assert.True(route.SoftwareVideo);
        Assert.Equal(sdr, route.ConsoleToneMap);
        Assert.Equal(!sdr, Route(file, sdr: sdr, stage: false).SoftwareVideo);
        file.Plan.Source!.Height = file.Versions[0].VideoTracks![0].Height = 2160;
        Assert.False(Route(file, sdr: sdr).SoftwareVideo);
    }

    [Theory]
    [InlineData(7, false)]
    [InlineData(7, true)]
    [InlineData(8, false)]
    [InlineData(8, true)]
    public void DolbyVisionBaseLayersUseSoftwareWithoutProcessingDolbyMetadata(int profile, bool sdr)
    {
        var file = File("hevc", "main 10", 10, 1920, 1080, 24, "yuv420p10le", "dolby_vision");
        file.Plan.Source!.DolbyVisionProfile = profile;
        file.Plan.Source.DvBlCompatId = 1;
        file.Plan.DecisionReason = sdr ? PlaybackProtocol.ClientManagedDynamicRangeReason
            : profile == 7 ? PlaybackProtocol.ClientDolbyVision7ToHdr10 : PlaybackProtocol.ClientDolbyVision8BaseLayerReason;
        file.Plan.EffectiveRecipe ??= new();
        file.Plan.EffectiveRecipe.DynamicRange = sdr ? "dolby_vision" : "hdr10";
        var route = Route(file, sdr: sdr);
        Assert.True(route.SoftwarePreferred);
        Assert.True(route.SoftwareFallback);
        Assert.Equal(profile == 7, route.DolbyVision7BaseLayer);
        Assert.Equal(sdr, route.ConsoleToneMap);
    }

    [Theory]
    [InlineData(30.0, true)]
    [InlineData(60.0, false)]
    public void TheChromaLimitStillAppliesWhenAProfileLooksHardwareCompatible(double fps, bool software)
    {
        var file = File("hevc", "main 10", 10, 1920, 1080, fps, "yuv422p10le");
        Assert.Equal(software, Route(file).SoftwarePreferred);
        Assert.Equal(software, Route(file).SoftwareVideo);
    }

    [Fact]
    public void UnknownHeightAndAMismatchedCatalogStreamKeepHardware()
    {
        var file = File("hevc", "main 10", 10, 1920, 1080, 24, "yuv420p10le");
        file.Plan.Source!.Height = null;
        Assert.False(Route(file).SoftwareVideo);
        file.Plan.Source.Height = 1080;
        file.Versions[0].VideoTracks![0].Height = 720;
        Assert.False(Route(file).SoftwareVideo);
    }

    [Fact]
    public void NoDolbyVisionBaseLayerAndNoSoftwareClaimsKeepHardware()
    {
        var file = File("hevc", "main 10", 10, 1920, 1080, 24, "yuv420p10le");
        Assert.False(Route(file, device: SoftwareDecodePolicy.WithoutSoftwareVideo(Preferred)).SoftwareVideo);
        Assert.False(Route(file, ffmpeg: false).SoftwareVideo);
        file.Plan.Source!.DolbyVisionProfile = 5;
        Assert.False(Route(file).SoftwareVideo);
        file.Plan.Source.DolbyVisionProfile = null;
        file.Versions[0].VideoTracks![0].Profile = null;
        Assert.False(Route(file).SoftwareVideo);
        file.Versions[0].VideoTracks![0].Profile = "main 10";
        Assert.False(Route((file.Plan, [])).SoftwareVideo);
    }

    [Theory]
    [InlineData("server_remux_progressive", true)]
    [InlineData("server_remux_hls", true)]
    [InlineData("server_transcode_hls", false)]
    public void PackagesNeedProofOfTheDeliveredStream(string delivery, bool software)
    {
        var file = File("hevc", "main 10", 10, 1920, 1080, 24, "yuv420p10le", delivery: delivery);
        Assert.Equal(software, Route(file).SoftwarePreferred);
        file.Plan.EffectiveRecipe ??= new();
        file.Plan.EffectiveRecipe.Width = 1280; // The catalog describes the source, not these output pixels.
        Assert.False(Route(file).SoftwarePreferred);
    }

    [Fact]
    public void ADownscaleOnSoftwareFramesKeepsTheStageAndNativeHlsKeepsItsDecoder()
    {
        var file = File("hevc", "main 10", 10, 1920, 1080, 24, "yuv420p10le");
        var route = Route(file, display: (1280, 720));
        Assert.True(route.SoftwareVideo);
        Assert.True(route.ConsoleDownscale);
        file.Plan.Delivery = "server_remux_hls";
        Assert.False(Route(file, hls: false).SoftwareVideo);
    }

    private static FFmpegMediaSource Source(string codec)
    {
        var source = new FFmpegMediaSource();
        source.VideoStreams.Add(new() { StreamIndex = 0, CodecName = codec, DecoderEngine = DecoderEngine.FFmpegSoftwareDecoder });
        return source;
    }
}
