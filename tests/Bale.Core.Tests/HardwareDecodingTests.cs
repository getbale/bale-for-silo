using Bale.Core.Api.Models;
using Bale.Core.Detail;
using Bale.Core.Playback;
using Bale.Core.Settings;
using Bale.Xbox.Services;
using FFmpegInteropX;
using Windows.Media.Core;
using Windows.Media.MediaProperties;
using Windows.Storage;
using static Bale.Core.Tests.SoftwareFallbackTests;

namespace Bale.Core.Tests;

[Collection("Player seek")]
public sealed class HardwareDecodingTests
{
    private static DeviceCapabilities Preferred => SoftwareDecodePolicy.ForHardwarePreference(Device, true);

    private static PlaybackRouteDecision Route((PlaybackPlan Plan, FileVersion[] Versions) file, bool enabled = true,
        DeviceCapabilities? device = null, bool sdr = false, bool stage = true, bool ffmpeg = true,
        bool hls = true, (int Width, int Height)? display = null) =>
        PlaybackRoutePolicy.Decide(file.Plan, false, ffmpegEnabled: ffmpeg, sdrOutput: sdr, versions: file.Versions,
            hlsThroughFfmpeg: hls, hardwareDecode: Device.VideoDecode, softwareDecode: (device ?? Preferred).VideoDecode,
            softwareStage: stage, hardwareOnlyAbove1080p: enabled, display: display, sdrDownscale: stage);

    [Theory]
    [InlineData(null, "on")]
    [InlineData("on", "on")]
    [InlineData("above_1080p", "above_1080p")]
    [InlineData("unknown", "on")]
    public void LocalPreferenceDefaultsToOnAndThePickerChecksIt(string? stored, string expected)
    {
        var values = ApplicationData.Current.LocalSettings.Values;
        try
        {
            values[nameof(AppSettings.HardwareDecodingMode)] = stored;
            Assert.Equal(expected, AppSettings.HardwareDecodingMode);
            var picker = HardwareDecoding.Picker(AppSettings.HardwareDecodingMode);
            Assert.Equal("Hardware Decoding", picker.Title);
            Assert.Equal(new[] { "On", "4K Only" }, picker.Options.Select(option => option.Label));
            Assert.Equal(new[] { "on", "above_1080p" }, picker.Options.Select(option => option.Id));
            Assert.Equal(expected == "above_1080p" ? "4K Only" : "On", HardwareDecoding.Label(AppSettings.HardwareDecodingMode));
            Assert.StartsWith("4K Only uses software for supported video at 1080p and below", HardwareDecoding.Description);
            Assert.Equal(expected, picker.SelectedId);
            AppSettings.HardwareDecodingMode = HardwareDecoding.Above1080p;
            Assert.Equal(HardwareDecoding.Above1080p, values[nameof(AppSettings.HardwareDecodingMode)]);
            AppSettings.HardwareDecodingMode = "invalid";
            Assert.Null(values[nameof(AppSettings.HardwareDecodingMode)]);
            values[nameof(AppSettings.HardwareDecodingMode)] = 1;
            Assert.Equal(HardwareDecoding.On, AppSettings.HardwareDecodingMode);
        }
        finally { values.Remove(nameof(AppSettings.HardwareDecodingMode)); }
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
        var config = FfmpegSource.Configuration(route);
        Assert.Equal(VideoDecoderMode.ForceFFmpegSoftwareDecoder, config.Video.VideoDecoderMode);
        Assert.Equal("16", config.FFmpegOptions["bale_decode_ahead_frames"]);
        Assert.DoesNotContain("bale_av1_decoder", config.FFmpegOptions.Keys);
        var stats = new PlaybackStats { VideoDecoderName = FfmpegSource.DecoderName(DecoderEngine.FFmpegSoftwareDecoder) };
        Assert.Contains(("Video", "FFmpeg software"), stats.OfficialSections().SelectMany(section => section.Rows));
        Assert.Contains(("Video", "FFmpeg software"), stats.HudRows());
        var source = Source(codec);
        FfmpegSource.ValidateVideoDecoders(source, route);
        source.VideoStreams[0].DecoderEngine = DecoderEngine.SystemDecoder;
        Assert.Throws<InvalidDataException>(() => FfmpegSource.ValidateVideoDecoders(source, route));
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
        Assert.Equal(sdr ? "1" : null, FfmpegSource.Configuration(route).FFmpegOptions.GetValueOrDefault("bale_tonemap"));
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
        var config = FfmpegSource.Configuration(route);
        Assert.Equal(VideoDecoderMode.ForceFFmpegSoftwareDecoder, config.Video.VideoDecoderMode);
        if (profile == 7)
        {
            var source = Source("hevc");
            source.VideoStreams.Add(new() { StreamIndex = 1, CodecName = "hevc", DecoderEngine = DecoderEngine.FFmpegSoftwareDecoder });
            FfmpegSource.ValidateVideoDecoders(source, route);
            using var guard = new FfmpegVideoOutputGuard(source, () => { }, toneMap: sdr,
                baseLayerStreamIndex: 0, softwareStage: true);
            var format = Output(sdr);
            Assert.NotNull(source.Source.Request(new VideoStreamDescriptor { EncodingProperties = format }).Sample);
            source.VideoStreams[0].StreamIndex = 2; // An enhancement layer may never replace the selected base layer.
            Assert.Null(source.Source.Request(new VideoStreamDescriptor { EncodingProperties = format }).Sample);
        }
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
        Assert.Equal("1", FfmpegSource.Configuration(route).FFmpegOptions["bale_tonemap"]);
        file.Plan.Delivery = "server_remux_hls";
        Assert.False(Route(file, hls: false).SoftwareVideo);
    }

    private static FFmpegMediaSource Source(string codec)
    {
        var source = new FFmpegMediaSource();
        source.VideoStreams.Add(new() { StreamIndex = 0, CodecName = codec, DecoderEngine = DecoderEngine.FFmpegSoftwareDecoder });
        return source;
    }

    private static VideoEncodingProperties Output(bool sdr)
    {
        var format = new VideoEncodingProperties { Subtype = "P010" };
        format.Properties[FfmpegVideoOutputGuard.Primaries] = sdr ? 2u : 9u;
        format.Properties[FfmpegVideoOutputGuard.Transfer] = sdr ? 5u : 15u;
        format.Properties[FfmpegVideoOutputGuard.Matrix] = sdr ? 1u : 4u;
        format.Properties[FfmpegVideoOutputGuard.Range] = 2u;
        if (sdr) format.Properties[FfmpegVideoOutputGuard.ToneMapped] = 1u;
        return format;
    }

    [Theory]
    [InlineData("FFmpegSoftwareDecoder", "truehd", true, "MLP (Rust)")]
    [InlineData("FFmpegSoftwareDecoder", "TrueHD", true, "MLP (Rust)")]
    [InlineData("FFmpegSoftwareDecoder", "truehd", false, "FFmpeg software")]
    [InlineData("FFmpegSoftwareDecoder", "flac", true, "FFmpeg software")]
    [InlineData("FFmpegSoftwareDecoder", null, true, "FFmpeg software")]
    [InlineData("SystemDecoder", "ac3", true, "System Decoder")]
    public void AudioDecoderNameNamesBaleGpuTrueHd(string engine, string? codec, bool trueHd, string expected) =>
        Assert.Equal(expected, FfmpegSource.AudioDecoderName(Enum.Parse<DecoderEngine>(engine), codec, trueHd));

    [Theory]
    [InlineData("FFmpegSoftwareDecoder", "flac", true, "FLAC (Rust)")]
    [InlineData("FFmpegSoftwareDecoder", "flac", false, "FFmpeg software")]
    [InlineData("FFmpegSoftwareDecoder", "truehd", true, "FFmpeg software")]
    [InlineData("SystemDecoder", "flac", true, "System Decoder")]
    [InlineData("FFmpegSoftwareDecoder", "opus", true, "FFmpeg software")]
    public void AudioDecoderNameNamesBaleGpuFlac(string engine, string? codec, bool flac, string expected) =>
        Assert.Equal(expected, FfmpegSource.AudioDecoderName(Enum.Parse<DecoderEngine>(engine), codec, false, flac));

    [Theory]
    [InlineData("FFmpegSoftwareDecoder", "opus", true, "Opus (Rust)")]
    [InlineData("FFmpegSoftwareDecoder", "opus", false, "FFmpeg software")]
    [InlineData("FFmpegSoftwareDecoder", "flac", true, "FFmpeg software")]
    public void AudioDecoderNameNamesBaleGpuOpus(string engine, string? codec, bool opus, string expected) =>
        Assert.Equal(expected, FfmpegSource.AudioDecoderName(Enum.Parse<DecoderEngine>(engine), codec, false, false, opus));

    [Theory]
    [InlineData("FFmpegSoftwareDecoder", "vorbis", true, "Vorbis (Rust)")]
    [InlineData("FFmpegSoftwareDecoder", "vorbis", false, "FFmpeg software")]
    [InlineData("FFmpegSoftwareDecoder", "opus", true, "FFmpeg software")]
    public void AudioDecoderNameNamesBaleGpuVorbis(string engine, string? codec, bool vorbis, string expected) =>
        Assert.Equal(expected, FfmpegSource.AudioDecoderName(Enum.Parse<DecoderEngine>(engine), codec, false, false, false, vorbis));

    [Theory]
    [InlineData("FFmpegSoftwareDecoder", "alac", true, "ALAC (Rust)")]
    [InlineData("FFmpegSoftwareDecoder", "alac", false, "FFmpeg software")]
    [InlineData("FFmpegSoftwareDecoder", "vorbis", true, "FFmpeg software")]
    public void AudioDecoderNameNamesBaleGpuAlac(string engine, string? codec, bool alac, string expected) =>
        Assert.Equal(expected, FfmpegSource.AudioDecoderName(Enum.Parse<DecoderEngine>(engine), codec, false, false, false, false, alac));

    [Theory]
    [InlineData("FFmpegSoftwareDecoder", "mp2", true, "MPEG audio (Rust)")]
    [InlineData("FFmpegSoftwareDecoder", "mp2float", true, "MPEG audio (Rust)")]
    [InlineData("FFmpegSoftwareDecoder", "mp1", true, "MPEG audio (Rust)")]
    [InlineData("FFmpegSoftwareDecoder", "mp2", false, "FFmpeg software")]
    [InlineData("FFmpegSoftwareDecoder", "alac", true, "FFmpeg software")]
    public void AudioDecoderNameNamesBaleGpuMp2(string engine, string? codec, bool mp2, string expected) =>
        Assert.Equal(expected, FfmpegSource.AudioDecoderName(Enum.Parse<DecoderEngine>(engine), codec, false, false, false, false, false, mp2));

    [Theory]
    [InlineData("FFmpegSoftwareDecoder", "pcm_s16le", true, "PCM (Rust)")]
    [InlineData("FFmpegSoftwareDecoder", "pcm_bluray", true, "PCM (Rust)")]
    [InlineData("FFmpegSoftwareDecoder", "pcm_dvd", true, "PCM (Rust)")]
    [InlineData("FFmpegSoftwareDecoder", "pcm_s24le", false, "FFmpeg software")]
    [InlineData("FFmpegSoftwareDecoder", "mp2", true, "FFmpeg software")]
    public void AudioDecoderNameNamesBaleGpuPcm(string engine, string? codec, bool pcm, string expected) =>
        Assert.Equal(expected, FfmpegSource.AudioDecoderName(Enum.Parse<DecoderEngine>(engine), codec, false, false, false, false, false, false, pcm));
}
