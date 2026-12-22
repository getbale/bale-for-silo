using System.Text.Json;
using Bale.Core.Api.Models;
using Bale.Core.Detail;
using Bale.Core.Playback;
using Bale.Xbox.Services;
using FFmpegInteropX;
using Windows.Media.Core;
using Windows.Media.MediaProperties;

namespace Bale.Core.Tests;

[Collection("Player seek")]
public sealed class ConsoleToneMapTests
{
    private static DeviceCapabilities Device => ConsoleEvidence.Default with
    {
        DisplayHdrEvidence = "exact", OriginalDynamicRangeMappingSupported = true,
        VideoCodecs = ["h264", "hevc", "vp9", "av1"],
        VideoDecode = [.. ConsoleEvidence.Default.VideoDecode, new("vp9", "hardware", [], [], [8, 10], 3840, 2160, 60, null, true)],
    };

    private static FileVersion Version(string codec = "hevc", long? depth = 10, string? transfer = "smpte2084") => new()
    {
        FileId = "file", CodecVideo = codec, Container = "mp4",
        VideoTracks = [new() { Codec = codec, BitDepth = depth, ColorTransfer = transfer,
            ColorPrimaries = "bt2020", ColorSpace = "bt2020nc", Width = 1920, Height = 1080, FrameRate = "24" }],
    };

    private static ItemDetail Detail(params FileVersion[] versions) =>
        new("item", "movie", "", null, null, null, null, null, [], null, [], [], null, [], null,
            "item", null, null, new(false, false, false), []) { Versions = versions };

    private static PlaybackStartRequestV3 Start(FileVersion version, DeviceCapabilities? device = null) =>
        PlaybackStartBuilder.Build(Detail(version), PlaybackSelection.Auto, "profile", "attempt", 25,
            device ?? Device, PlaybackTestSupport.Identity);

    private static bool Claimed(PlaybackStartRequestV3 start) => start.ClientPlaybackContext.Deliveries["original_http"]
        .ValidatedClaims.Contains(PlaybackProtocol.ClientManagedDynamicRangeClaim);

    [Theory]
    [InlineData("hevc", 10, "smpte2084", true)]
    [InlineData("h265", 10, "smpte2084", true)]
    [InlineData("hevc", 10, "arib-std-b67", true)]
    [InlineData("vp9", 10, "smpte2084", true)]
    [InlineData("vp9", 10, "arib-std-b67", true)]
    [InlineData("av1", 10, "smpte2084", false)]
    [InlineData("av1", 10, "arib-std-b67", false)]
    [InlineData("h264", 10, "smpte2084", false)]
    [InlineData("hevc", 8, "smpte2084", false)]
    [InlineData("hevc", 12, "smpte2084", false)]
    [InlineData("hevc", null, "smpte2084", false)]
    [InlineData("hevc", 10, null, false)]
    [InlineData("hevc", 10, "unknown", false)]
    [InlineData("hevc", 10, "bt709", false)]
    [InlineData("hevc", 10, "bt2020-10", false)]
    public void ClaimRequiresAnEligibleCodecDepthAndTransfer(string codec, int? depth, string? transfer, bool expected)
        => Assert.Equal(expected, Claimed(Start(Version(codec, depth, transfer))));

    [Fact]
    public void Hdr10PlusUsesPqAndDoesNotClaimNativeHdrSupport()
    {
        var version = Version();
        version.VideoTracks![0].Hdr10Plus = true;
        version.VideoTracks[0].VideoRangeType = "HDR10+";
        var start = Start(version);
        Assert.True(Claimed(start));
        Assert.False(start.ClientCapabilities.Hdr);
        Assert.False(start.ClientCapabilities.HdrDetails.Hdr10);
        Assert.False(start.ClientPlaybackContext.Output.HdrDetails.Hlg);
        Assert.False(start.AllowAlternateVersions);
        Assert.All(start.ClientPlaybackContext.Deliveries.Where(pair => pair.Key != "original_http"),
            pair => Assert.DoesNotContain(PlaybackProtocol.ClientManagedDynamicRangeClaim, pair.Value.ValidatedClaims));
        using var body = JsonDocument.Parse(JsonSerializer.Serialize(start, PlaybackJson.Default.PlaybackStartRequestV3));
        Assert.False(body.RootElement.GetProperty("allow_alternate_versions").GetBoolean());
        Assert.Contains(PlaybackProtocol.ClientManagedDynamicRangeClaim,
            body.RootElement.GetProperty("client_playback_context").GetProperty("deliveries").GetProperty("original_http")
                .GetProperty("validated_claims").EnumerateArray().Select(claim => claim.GetString()));
    }

    [Theory]
    [InlineData("hdr10")]
    [InlineData("hdr10plus")]
    [InlineData("hlg")]
    [InlineData("dv")]
    [InlineData("unknown")]
    [InlineData("missing-stage")]
    [InlineData("disabled-original")]
    [InlineData("ffmpeg-off")]
    public void OtherOutputsAndUnavailableStagesNeverClaim(string mode)
    {
        var device = mode switch
        {
            "hdr10" => Device with { Hdr = new() { Hdr10 = true } },
            "hdr10plus" => Device with { Hdr = new() { Hdr10Plus = true } },
            "hlg" => Device with { Hdr = new() { Hlg = true } },
            "dv" => Device with { Hdr = new() { DolbyVisionProfiles = [5] } },
            "unknown" => Device with { DisplayHdrEvidence = "unknown" },
            "missing-stage" => Device with { OriginalDynamicRangeMappingSupported = false },
            "disabled-original" => Device with { OriginalHttpSupported = false },
            _ => SoftwareDecodePolicy.WithoutFallbacks(Device),
        };
        Assert.False(Claimed(Start(Version(), device)));
    }

    [Theory]
    [InlineData("smpte2084", "bt2020", "bt2020nc", true)]
    [InlineData("smpte2084", "bt709", "bt709", true)]
    [InlineData("arib-std-b67", "bt2020", "bt2020nc", true)]
    [InlineData("arib-std-b67", "bt709", "bt709", false)]
    [InlineData("smpte2084", null, "bt2020nc", false)]
    [InlineData("smpte2084", "bt2020", null, false)]
    [InlineData("smpte2084", "bt2020", "bt709", false)]
    public void ColourFactsMustMatchTheStage(string transfer, string? primaries, string? matrix, bool expected)
    {
        var version = Version(transfer: transfer);
        version.VideoTracks![0].ColorPrimaries = primaries;
        version.VideoTracks[0].ColorSpace = matrix;
        Assert.Equal(expected, Claimed(Start(version)));
    }

    [Theory]
    [InlineData(5, 0, "smpte2084", true, false)]
    [InlineData(8, 1, "smpte2084", true, true)]
    [InlineData(8, 4, "arib-std-b67", true, true)]
    [InlineData(8, 2, "bt709", true, false)]
    [InlineData(8, 0, "smpte2084", true, false)]
    [InlineData(8, null, "smpte2084", true, false)]
    [InlineData(8, 4, "smpte2084", true, false)]
    [InlineData(8, 1, "arib-std-b67", true, false)]
    [InlineData(8, 1, "smpte2084", false, false)]
    [InlineData(7, 1, "smpte2084", true, true)]
    [InlineData(7, 0, "smpte2084", true, true)]
    [InlineData(7, null, "smpte2084", true, true)]
    [InlineData(7, 4, "arib-std-b67", true, false)]
    [InlineData(7, 1, "smpte2084", false, false)]
    [InlineData(9, 1, "smpte2084", true, false)]
    [InlineData(null, 1, "smpte2084", true, false)]
    public void DolbyVisionRequiresACompatibleBaseLayer(int? profile, int? compatibility, string transfer, bool baseLayer, bool expected)
    {
        var version = Version(transfer: transfer);
        var track = version.VideoTracks![0];
        track.DolbyVision = "Dolby Vision";
        track.DvConfigPresent = true;
        track.DvBlCompatIdPresent = true;
        track.DvProfile = profile;
        track.DvBlCompatId = compatibility;
        track.DvBlPresent = baseLayer;
        Assert.Equal(expected, Claimed(Start(version)));
        track.Codec = "vp9";
        Assert.False(Claimed(Start(version)));
    }

    [Fact]
    public void MissingInventoryAndInsufficientHardwareEvidenceFailClosed()
    {
        var version = Version();
        version.VideoTracks = null;
        Assert.False(Claimed(Start(version)));
        version.VideoTracks = [];
        Assert.False(Claimed(Start(version)));
        version.VideoTracks = [.. Version().VideoTracks!, .. Version().VideoTracks!];
        Assert.False(Claimed(Start(version)));
        Assert.False(Claimed(Start(Version(), Device with { VideoDecode = [] })));
        Assert.False(Claimed(Start(Version(), Device with { VideoDecode = [Device.VideoDecode[0]] })));
        version = Version();
        version.VideoTracks![0].Width = 7680;
        Assert.False(Claimed(Start(version)));
        Assert.False(Claimed(PlaybackStartBuilder.Build("file", "profile", "attempt", null,
            PlaybackSelection.Auto, Device, PlaybackTestSupport.Identity)));
    }

    [Fact]
    public void ClaimsFollowTheResolvedVersionIncludingExplicitPicks()
    {
        var hdr = Version();
        var av1 = Version("av1");
        av1.FileId = "other";
        var detail = Detail(hdr, av1) with { LastFileId = "other" };
        PlaybackStartRequestV3 Build(PlaybackSelection selection) => PlaybackStartBuilder.Build(detail,
            selection, "profile", "attempt", null, Device, PlaybackTestSupport.Identity);
        // The last-played file names only the edition; Auto resolves to the HDR file (server order).
        Assert.True(Claimed(Build(PlaybackSelection.Auto)));
        Assert.True(Claimed(Build(new("file"))));
        Assert.False(Claimed(Build(new("other"))));
    }

    [Theory]
    [InlineData("yuv420p10le", true)]
    [InlineData("p010le", true)]
    [InlineData("yuv422p10le", false)]
    [InlineData("yuv444p10le", false)]
    public void KnownPixelFormatsMustFitP010HardwareDecoding(string format, bool expected)
    {
        var version = Version();
        version.VideoTracks![0].PixelFormat = format;
        Assert.Equal(expected, Claimed(Start(version)));
    }

    [Fact]
    public void DolbyVisionPresenceFactsCannotBeMissingOrContradictory()
    {
        var version = Version();
        var track = version.VideoTracks![0];
        track.DvProfile = 8;
        track.DvBlCompatId = 1;
        track.DvBlPresent = true;
        track.DvConfigPresent = true;
        track.DvBlCompatIdPresent = true;
        Assert.True(Claimed(Start(version)));
        track.DvConfigPresent = null;
        Assert.False(Claimed(Start(version)));
        track.DvConfigPresent = true;
        track.DvBlCompatIdPresent = null;
        Assert.False(Claimed(Start(version)));
        track.DvBlCompatIdPresent = true;
        track.DvElPresent = true;
        Assert.False(Claimed(Start(version)));
        // Both profile 7 MEL and FEL discard enhancement pixels and use the HDR10 base.
        track.DvProfile = 7;
        foreach (var enhancement in new[] { "mel", "fel" })
        {
            track.DvEnhancementLayer = enhancement;
            Assert.True(Claimed(Start(version)));
        }
    }

    [Theory]
    [InlineData("2.1.0-bale.25", false)]
    [InlineData("2.1.0-bale.28", false)]
    [InlineData("2.1.0-bale.29", true)]
    [InlineData("2.1.0-bale.30", true)]
    [InlineData("2.1.0-bale.31", true)]
    [InlineData("2.1.0-bale.32", true)]
    [InlineData("2.1.0-bale.33", true)]
    [InlineData("2.1.0-bale.34", true)]
    [InlineData("2.1.0-bale.35", true)]
    [InlineData("2.1.0-bale.36", true)]
    [InlineData("2.1.0-bale.37", true)]
    [InlineData("2.1.0-bale.38", true)]
    [InlineData("2.1.0-bale.39", true)]
    [InlineData("2.1.0-bale.40", true)]
    [InlineData("2.1.0-bale.41", true)]
    [InlineData("2.1.0-bale.42", true)]
    [InlineData("2.1.0-bale.43", true)]
    [InlineData("2.1.0-bale.44", true)]
    [InlineData("2.1.0-bale.45", true)]
    [InlineData("2.1.0-bale.48", true)]
    [InlineData("2.1.0-bale.49", true)]
    [InlineData("2.1.0-bale.50", true)]
    [InlineData("2.1.0-bale.52", true)]
    [InlineData("2.1.0-bale.54", true)]
    [InlineData("2.1.0-bale.55", true)]
    [InlineData("2.1.0-bale.56", true)]
    [InlineData("2.1.0-bale.57", true)]
    [InlineData("2.1.0-bale.58", true)]
    [InlineData("2.1.0-bale.59", true)]
    [InlineData("2.1.0-bale.60", true)]
    [InlineData("2.1.0-bale.61", true)]
    [InlineData("2.1.0-bale.62", true)]
    [InlineData("2.1.0-bale.63", true)]
    [InlineData("2.1.0-bale.64", true)]
    [InlineData("2.1.0-bale.65", true)]
    [InlineData("2.1.0-bale.66", true)]
    [InlineData("2.1.0-bale.67", true)]
    [InlineData("2.1.0-bale.68", true)]
    [InlineData("2.1.0-bale.69", true)]
    [InlineData("2.1.0-bale.70", true)]
    [InlineData("2.1.0-bale.71", true)]
    [InlineData("2.1.0-bale.72", true)]
    [InlineData("2.1.0-bale.73", true)]
    [InlineData("2.1.0-bale.74", true)]
    [InlineData("2.1.0-bale.75", true)]
    [InlineData("2.1.0-bale.76", true)]
    [InlineData("2.1.0-bale.77", true)]
    [InlineData("2.1.0-bale.78", true)]
    [InlineData("2.1.0-bale.79", true)]
    [InlineData("2.1.0-bale.80", true)]
    [InlineData("2.1.0-bale.81", true)]
    [InlineData("2.1.0-bale.82", true)]
    [InlineData("2.1.0-bale.83", true)]
    [InlineData("2.1.0-bale.84", true)]
    [InlineData("2.1.0-bale.85", true)]
    [InlineData("2.1.0-bale.86", true)]
    [InlineData("2.1.0-bale.87", true)]
    [InlineData("2.1.0-bale.88", true)]
    [InlineData("2.1.0-bale.89", true)]
    [InlineData("2.1.0-bale.90", true)]
    [InlineData("2.1.0-bale.91", true)]
    [InlineData("2.1.0-bale.92", true)]
    [InlineData("2.1.0-bale.93", true)]
    [InlineData("2.1.0-bale.94", true)]
    [InlineData("2.1.0-bale.95", true)]
    [InlineData("2.1.0-bale.96", true)]
    [InlineData("2.1.0-bale.97", true)]
    [InlineData("2.1.0-bale.98", true)]
    [InlineData("2.1.0-bale.99", true)]
    [InlineData("2.1.0-bale.100", true)]
    [InlineData("2.1.0-bale.101", true)]
    [InlineData("2.1.0-bale.102", true)]
    [InlineData("2.1.0-bale.103", true)]
    [InlineData("2.1.0-bale.104", true)]
    [InlineData("2.1.0-bale.105", true)]
    [InlineData("2.1.0-bale.106", true)]
    [InlineData("2.1.0-bale.107", true)]
    [InlineData("2.1.0-bale.108", true)]
    [InlineData("2.1.0-bale.109", true)]
    [InlineData("2.1.0-bale.110", true)]
    [InlineData("2.1.0-bale.111", true)]
    [InlineData("2.1.0-bale.112", true)]
    [InlineData("2.1.0-bale.113", true)]
    [InlineData("2.1.0-bale.114", true)]
    [InlineData("2.1.0-bale.115", true)]
    [InlineData("2.1.0-bale.116", true)]
    [InlineData("2.1.0-bale.118", true)]
    [InlineData("2.1.0-bale.119", true)]
    [InlineData("2.1.0-bale.120", true)]
    [InlineData("2.1.0-bale.121", true)]
    [InlineData("2.1.0-bale.122", true)]
    [InlineData("2.1.0-bale.123", true)]
    [InlineData("2.1.0-bale.124", true)]
    [InlineData("2.1.0-bale.126", true)]
    [InlineData("2.1.0-bale.127", true)]
    [InlineData("2.1.0-bale.128", true)]
    [InlineData("2.1.0-bale.129", true)]
    [InlineData("2.1.0-bale.130", true)]
    [InlineData("2.1.0-bale.131", true)]
    [InlineData("2.1.0-bale.132", true)]
    [InlineData("2.1.0-bale.133", true)]
    [InlineData("2.1.0-bale.134", true)]
    [InlineData("2.1.0-bale.135", true)]
    [InlineData("2.1.0-bale.136", true)]
    [InlineData("2.1.0-bale.137", true)]
    [InlineData("2.1.0-bale.138", true)]
    [InlineData("2.1.0-bale.140", true)]
    [InlineData("2.1.0-bale.141", true)]
    [InlineData("2.1.0-bale.144", true)]
    [InlineData("2.1.0-bale.29-beta", false)]
    [InlineData("2.1.0", false)]
    public void ProductionStageRequiresTheHlgCapableWrapper(string version, bool supported) =>
        Assert.Equal(supported, ConsoleToneMapPolicy.WrapperSupported(version));

    [Theory]
    [InlineData("hdr10")]
    [InlineData("hdr10plus")]
    [InlineData("hlg")]
    [InlineData("dolby_vision")]
    public void HdrOriginalsOnSdrAlwaysUseTheToneMapRouteEvenWithoutTheDecisionReason(string range)
    {
        var plan = Plan(range);
        var route = PlaybackRoutePolicy.Decide(plan, false, sdrOutput: true);
        Assert.True(route.UseFfmpeg);
        Assert.True(route.ConsoleToneMap);
        Assert.False(route.SoftwareVideo);
        Assert.False(PlaybackRoutePolicy.Decide(plan, false, sdrOutput: false).ConsoleToneMap);
        Assert.True(PlaybackRoutePolicy.Decide(plan, false, sdrOutput: false).UseFfmpeg); // Every original reads through FFmpeg.
        Assert.True(PlaybackRoutePolicy.Decide(plan, false, ffmpegEnabled: false, sdrOutput: true).ConsoleToneMap);
        plan.Delivery = "server_transcode_hls";
        Assert.False(PlaybackRoutePolicy.Decide(plan, true, sdrOutput: true).ConsoleToneMap);
        plan.Delivery = "progressive";
        Assert.False(PlaybackRoutePolicy.Decide(plan, false, sdrOutput: true).ConsoleToneMap);
    }

    [Fact]
    public void ExistingDolbyVision82SdrBaseLayerDoesNotNeedAToneMap()
    {
        var plan = Plan("dolby_vision");
        plan.DecisionReason = PlaybackProtocol.ClientDolbyVision8BaseLayerReason;
        plan.Source!.DolbyVisionProfile = 8;
        plan.Source.DvBlCompatId = 2;
        plan.EffectiveRecipe = new() { DynamicRange = "sdr" };
        var route = PlaybackRoutePolicy.Decide(plan, false, sdrOutput: true);
        Assert.True(route.UseFfmpeg);
        Assert.True(route.DolbyVisionBaseLayer);
        Assert.False(route.ConsoleToneMap);
        Assert.Equal(VideoDecoderMode.ForceSystemDecoder, FfmpegSource.Configuration(route).Video.VideoDecoderMode);
    }

    [Fact]
    public void DecisionReasonForcesTheRouteEvenIfRangeFactsAreAbsent()
    {
        var plan = Plan(null);
        Assert.False(PlaybackRoutePolicy.Decide(plan, false, sdrOutput: true).ConsoleToneMap);
        plan.DecisionReason = PlaybackProtocol.ClientManagedDynamicRangeReason;
        Assert.True(PlaybackRoutePolicy.Decide(plan, false, sdrOutput: true).ConsoleToneMap);
        Assert.Equal("SDR / console tone map", DebugHdrPlayback.Output(false, plan, consoleToneMap: true));
    }

    [Theory]
    [InlineData("hevc")]
    [InlineData("vp9")]
    public void FailedMappingDropsOnlyTheRangeClaimAndPreservesRecoveryAndSeekContext(string codec)
    {
        var start = Start(Version(codec)) with { Metered = true, BandwidthCapKbps = 12000 };
        var plan = Plan("hdr10");
        plan.Source!.VideoCodec = codec;
        plan.SelectedTracks = new() { Audio = new() { Id = "chosen-audio", Index = 1 } };
        var route = PlaybackRoutePolicy.Decide(plan, false, sdrOutput: true);
        var request = PlaybackReplan.ForFailure(start, plan, "mount", ["prior"], 1, 125,
            PlaybackReplan.Classify(unchecked((int)0x80070057), true, false), route);
        Assert.DoesNotContain(PlaybackProtocol.ClientManagedDynamicRangeClaim,
            request.ClientPlaybackContext.Deliveries["original_http"].ValidatedClaims);
        Assert.Contains(PlaybackProtocol.ClientSelectedAudioTrackClaim, request.ClientPlaybackContext.Deliveries["original_http"].ValidatedClaims);
        Assert.Same(start.ClientCapabilities, request.ClientCapabilities);
        Assert.Same(start.ClientFeatures, request.ClientFeatures);
        Assert.Same(start.ClientPlaybackContext.Output, request.ClientPlaybackContext.Output);
        Assert.Equal("Console tone mapping failed; server tone mapping required.", request.Failure!.Message);
        Assert.Equal(new[] { "prior", "key" }, request.AttemptedPlanKeys);
        Assert.Equal("plan", request.FailedPlanId);
        Assert.Equal("mount", request.PlanAttemptId);
        Assert.Equal("attempt", request.PlaybackAttemptId);
        Assert.Equal(125, request.PositionSeconds);
        Assert.Equal(new PlaybackTrackIdentityV3("chosen-audio", 1), request.SelectedTracks.Audio);
        Assert.Equal(12000, request.BandwidthCapKbps);
        Assert.True(request.Metered);
        Assert.True(Claimed(start));
        Assert.Contains(PlaybackProtocol.ClientManagedDynamicRangeClaim,
            PlaybackReplan.ForSeek(start, plan, "mount", [], 1, 130).ClientPlaybackContext.Deliveries["original_http"].ValidatedClaims);
        Assert.DoesNotContain(PlaybackProtocol.ClientManagedDynamicRangeClaim,
            PlaybackReplan.ForHdrOutputFailure(start, plan, "mount", [], 1, 130).ClientPlaybackContext.Deliveries["original_http"].ValidatedClaims);
    }

    [Theory]
    [InlineData(null, null, "Automatic", "1", true, true)]
    [InlineData("Auto", null, "Automatic", "1", true, true)]
    [InlineData("Auto", "Bt2390", "Automatic", "1", true, true)]
    [InlineData("Auto", "Hable", "Automatic", "2", true, true)]
    [InlineData("Auto", "Off", "Automatic", "0", false, false)]
    [InlineData("System", null, "ForceSystemDecoder", null, false, false)]
    [InlineData("Software", null, "ForceFFmpegSoftwareDecoder", null, false, false)]
    public void ProductionConfigurationAndDebugOverridesAgreeWithClaimAndGuard(string? decoder, string? curve,
        string mode, string? option, bool claim, bool guard)
    {
        var tuning = new DebugFfmpegInputTuning(Decoder: decoder is null ? null : Enum.Parse<DebugFfmpegDecoder>(decoder),
            ToneMap: curve is null ? null : Enum.Parse<DebugToneMap>(curve));
        Assert.Equal(claim, Claimed(Start(Version(), tuning.ToneMapCapabilities(Device))));
        var route = PlaybackRoutePolicy.Decide(Plan("hdr10"), false, sdrOutput: true);
        var config = FfmpegSource.Configuration(route, tuning);
        Assert.Equal(mode, config.Video.VideoDecoderMode.ToString());
        Assert.Equal(option, config.FFmpegOptions.GetValueOrDefault("bale_tonemap"));
        Assert.Equal(guard, tuning.RequiresToneMapGuard(route));
        Assert.DoesNotContain("bale_zero_copy", config.FFmpegOptions.Keys);
        if (decoder is null)
            Assert.Equal("1", FfmpegSource.Configuration(route).FFmpegOptions["bale_tonemap"]);
    }

    [Fact]
    public void ProductionRejectsSoftwareAndSystemDecoderFallbacksOnTheToneMapRoute()
    {
        var route = PlaybackRoutePolicy.Decide(Plan("hdr10"), false, sdrOutput: true);
        foreach (var engine in Enum.GetValues<DecoderEngine>())
        {
            var source = new FFmpegMediaSource();
            source.VideoStreams.Add(new() { CodecName = "hevc", DecoderEngine = engine });
            var error = Record.Exception(() => FfmpegSource.ValidateVideoDecoders(source, route));
            if (engine == DecoderEngine.FFmpegD3D11HardwareDecoder) Assert.Null(error);
            else Assert.IsType<InvalidDataException>(error);
        }
        Assert.Throws<InvalidDataException>(() => FfmpegSource.Configuration(route with { VideoCodec = "av1" }));
    }

    [Fact]
    public void GuardReleasesTheSamplesItsWrappersHoldAtAFixedInterval()
    {
        var source = new FFmpegMediaSource();
        source.VideoStreams.Add(new() { DecoderEngine = DecoderEngine.FFmpegD3D11HardwareDecoder });
        var releases = 0;
        using var guard = new FfmpegVideoOutputGuard(source, () => { }) { ReleaseSamples = () => releases++ };
        for (var i = 1; i < FfmpegVideoOutputGuard.CollectEvery; i++) source.Source.Request(new object());
        Assert.Equal(0, releases); // Audio requests count: their samples are the ones that pile up.
        source.Source.Request(new VideoStreamDescriptor { EncodingProperties = SdrFormat() });
        Assert.Equal(1, releases);
        for (var i = 0; i < FfmpegVideoOutputGuard.CollectEvery; i++) source.Source.Request(new object());
        Assert.Equal(2, releases);
    }

    [Fact]
    public void GuardRejectsADeclinedStageBeforePresentingAndDetachesOnDispose()
    {
        var source = new FFmpegMediaSource();
        source.VideoStreams.Add(new() { DecoderEngine = DecoderEngine.FFmpegD3D11HardwareDecoder });
        var failures = 0;
        using var guard = new FfmpegVideoOutputGuard(source, () => failures++);
        source.Source.Request(new object()); // Audio descriptor is not a video failure.
        var format = SdrFormat();
        Assert.NotNull(source.Source.Request(new VideoStreamDescriptor { EncodingProperties = format }).Sample);
        Assert.Equal(0, failures);
        // A container tagged BT.709 over HLG declines the stage; its output remains P010, unmarked.
        format.Properties.Remove(FfmpegVideoOutputGuard.ToneMapped);
        Assert.Null(source.Source.Request(new VideoStreamDescriptor { EncodingProperties = format }).Sample);
        Assert.Equal(1, source.Source.Errors);
        Assert.Equal(1, failures);
        Assert.Null(source.Source.Request(new VideoStreamDescriptor { EncodingProperties = SdrFormat() }).Sample);
        Assert.Equal(1, failures); // Latch, never recover more than once for a mount.
        guard.Dispose();
        Assert.Equal(0, source.Source.Observers);
    }

    [Theory]
    [InlineData(3840L, 2160L, 1920, 1080, true)]
    [InlineData(3840L, 1600L, 1920, 1080, true)]
    [InlineData(3840L, 2160L, 3840, 2160, false)]
    [InlineData(1920L, 1080L, 1920, 1080, false)]
    [InlineData(1280L, 720L, 1920, 1080, false)]
    [InlineData(null, null, 1920, 1080, false)]
    [InlineData(3840L, 2160L, null, null, false)]
    public void ToneMapDownscalesOnlyWhenTheVideoIsLargerThanTheDisplay(long? width, long? height, int? displayWidth,
        int? displayHeight, bool downscale) =>
        Assert.Equal(downscale, ConsoleToneMapPolicy.DownscaleToDisplay(width, height, displayWidth, displayHeight));

    [Fact]
    public void TheSdrDownscaleRouteIsGuardedLikeTheToneMapInDebugBuilds()
    {
        var downscale = new PlaybackRouteDecision(true, false, "vp9", "aac", 0, 3840, 2160, ConsoleDownscale: true);
        Assert.True(new DebugFfmpegInputTuning().RequiresToneMapGuard(downscale));
        Assert.False(new DebugFfmpegInputTuning(Decoder: DebugFfmpegDecoder.System).RequiresToneMapGuard(downscale));
        Assert.Equal("1", FfmpegSource.Configuration(downscale).FFmpegOptions["bale_tonemap"]);
        Assert.Equal("Automatic", FfmpegSource.Configuration(downscale).Video.VideoDecoderMode.ToString());
    }

    [Fact]
    public void ToneMapRouteGetsDisplaySizedOutputOnlyWhenTheVideoIsLarger()
    {
        var uhd = new PlaybackRouteDecision(true, false, "hevc", "eac3", 0, 3840, 2160, ConsoleToneMap: true);
        var config = FfmpegSource.Configuration(uhd);
        FfmpegSource.ApplyDisplaySize(config, uhd, (1920, 1080));
        if (ConsoleToneMapPolicy.DownscaleWrapperSupported(FfmpegWrapperVersion.Value))
        {
            Assert.Equal("1920", config.FFmpegOptions["bale_tonemap_output_width"]);
            Assert.Equal("1080", config.FFmpegOptions["bale_tonemap_output_height"]);
        }
        foreach (var (route, display) in new (PlaybackRouteDecision, (int, int)?)[]
        {
            (uhd, (3840, 2160)), // a 4K display: MF does not scale
            (uhd, null), // display unknown
            (uhd with { ConsoleToneMap = false }, (1920, 1080)), // no stage: nothing to size
            (uhd with { VideoWidth = 1920, VideoHeight = 1080 }, (1920, 1080)),
        })
        {
            var other = FfmpegSource.Configuration(route);
            FfmpegSource.ApplyDisplaySize(other, route, display);
            Assert.DoesNotContain("bale_tonemap_output_width", other.FFmpegOptions.Keys);
        }
    }

    [Theory]
    [InlineData("2.1.0-bale.37", false)]
    [InlineData("2.1.0-bale.38", true)]
    [InlineData("2.1.0-bale.39", true)]
    [InlineData("2.1.0-bale.40", true)]
    [InlineData("2.1.0-bale.41", true)]
    [InlineData("2.1.0-bale.42", true)]
    [InlineData("2.1.0-bale.43", true)]
    [InlineData("2.1.0-bale.44", true)]
    [InlineData("2.1.0-bale.45", true)]
    [InlineData("2.1.0-bale.48", true)]
    [InlineData("2.1.0-bale.49", true)]
    [InlineData("2.1.0-bale.50", true)]
    [InlineData("2.1.0-bale.52", true)]
    [InlineData("2.1.0-bale.54", true)]
    [InlineData("2.1.0-bale.55", true)]
    [InlineData("2.1.0-bale.56", true)]
    [InlineData("2.1.0-bale.57", true)]
    [InlineData("2.1.0-bale.58", true)]
    [InlineData("2.1.0-bale.59", true)]
    [InlineData("2.1.0-bale.60", true)]
    [InlineData("2.1.0-bale.61", true)]
    [InlineData("2.1.0-bale.62", true)]
    [InlineData("2.1.0-bale.63", true)]
    [InlineData("2.1.0-bale.64", true)]
    [InlineData("2.1.0-bale.65", true)]
    [InlineData("2.1.0-bale.66", true)]
    [InlineData("2.1.0-bale.67", true)]
    [InlineData("2.1.0-bale.68", true)]
    [InlineData("2.1.0-bale.69", true)]
    [InlineData("2.1.0-bale.70", true)]
    [InlineData("2.1.0-bale.71", true)]
    [InlineData("2.1.0-bale.72", true)]
    [InlineData("2.1.0-bale.73", true)]
    [InlineData("2.1.0-bale.74", true)]
    [InlineData("2.1.0-bale.75", true)]
    [InlineData("2.1.0-bale.76", true)]
    [InlineData("2.1.0-bale.77", true)]
    [InlineData("2.1.0-bale.78", true)]
    [InlineData("2.1.0-bale.79", true)]
    [InlineData("2.1.0-bale.80", true)]
    [InlineData("2.1.0-bale.81", true)]
    [InlineData("2.1.0-bale.82", true)]
    [InlineData("2.1.0-bale.83", true)]
    [InlineData("2.1.0-bale.84", true)]
    [InlineData("2.1.0-bale.85", true)]
    [InlineData("2.1.0-bale.86", true)]
    [InlineData("2.1.0-bale.87", true)]
    public void DisplaySizedOutputNeedsWrapperBale38(string version, bool supported) =>
        Assert.Equal(supported, ConsoleToneMapPolicy.DownscaleWrapperSupported(version));

    [Fact]
    public void GuardRejectsEightBitStageOutputUnlessBaleGpuLacksP010()
    {
        var format = SdrFormat();
        format.Subtype = "NV12";
        // 10-bit rule: with P010 available, NV12 after the stage is an 8-bit result of processing.
        Assert.False(FfmpegVideoOutputGuard.IsSdrOutput(format));
        Assert.True(FfmpegVideoOutputGuard.IsSdrOutput(format, allowNv12: true));
    }

    [Fact]
    public void GuardAcceptsMarkedNv12OnlyWhenBaleRequested8BitStageOutput()
    {
        var format = SdrFormat();
        format.Subtype = "NV12";
        // Phase 2: requested dithered NV12 is the stage's own output, so it must carry the tone-map mark.
        Assert.True(FfmpegVideoOutputGuard.IsSdrOutput(format, nv12Requested: true));
        Assert.False(FfmpegVideoOutputGuard.IsSdrOutput(format));
        format.Properties.Remove(FfmpegVideoOutputGuard.ToneMapped);
        Assert.False(FfmpegVideoOutputGuard.IsSdrOutput(format, nv12Requested: true));
        format.Properties[FfmpegVideoOutputGuard.ToneMapped] = 1u;
        format.Properties[new("5fb0fce9-be5c-4935-a811-ec838f8eed93")] = 15u; // never HDR tags
        Assert.False(FfmpegVideoOutputGuard.IsSdrOutput(format, nv12Requested: true));
        // An older wrapper ignores the key and keeps marked P010: still accepted.
        Assert.True(FfmpegVideoOutputGuard.IsSdrOutput(SdrFormat(), nv12Requested: true));

        var source = new FFmpegMediaSource();
        source.VideoStreams.Add(new() { DecoderEngine = DecoderEngine.FFmpegD3D11HardwareDecoder });
        var nv12 = SdrFormat();
        nv12.Subtype = "NV12";
        var failures = 0;
        using (new FfmpegVideoOutputGuard(source, () => failures++, nv12Requested: true))
            Assert.NotNull(source.Source.Request(new VideoStreamDescriptor { EncodingProperties = nv12 }).Sample);
        Assert.Equal(0, failures);
        var unrequested = new FFmpegMediaSource();
        unrequested.VideoStreams.Add(new() { DecoderEngine = DecoderEngine.FFmpegD3D11HardwareDecoder });
        using (new FfmpegVideoOutputGuard(unrequested, () => failures++))
            Assert.Null(unrequested.Source.Request(new VideoStreamDescriptor { EncodingProperties = nv12 }).Sample);
        Assert.Equal(1, failures);
    }

    [Fact]
    public void StageOutputDepthKeyFollowsTheEngineOutputDecision()
    {
        var uhd = new PlaybackRouteDecision(true, false, "hevc", "eac3", 0, 3840, 2160, ConsoleToneMap: true);
        var eight = new EngineOutputDecision("bgra", "nv12", "console stage writes dithered NV12 (SDR 8-bit display)", 8, "SDR 8-bit display");
        var ten = new EngineOutputDecision("bgra", "p010", "SDR 8-bit display: 8-bit output", 10, "bale_gpu without dithered NV12");
        var config = FfmpegSource.Configuration(uhd);
        Assert.True(FfmpegSource.ApplyStageOutputDepth(config, uhd, eight));
        Assert.Equal("8", config.FFmpegOptions["bale_tonemap_output_depth"]);
        // Unset (not "10") keeps today's P010 for every other decision.
        Assert.False(FfmpegSource.ApplyStageOutputDepth(config, uhd, ten));
        Assert.DoesNotContain("bale_tonemap_output_depth", config.FFmpegOptions.Keys);
        var downscale = new PlaybackRouteDecision(true, false, "vp9", "aac", 0, 3840, 2160, ConsoleDownscale: true);
        var down = FfmpegSource.Configuration(downscale);
        Assert.True(FfmpegSource.ApplyStageOutputDepth(down, downscale, eight));
        Assert.Equal("8", down.FFmpegOptions["bale_tonemap_output_depth"]);
        // No stage, or a stage a debug override removed: never requested.
        var plain = uhd with { ConsoleToneMap = false };
        var none = FfmpegSource.Configuration(plain);
        Assert.False(FfmpegSource.ApplyStageOutputDepth(none, plain, eight));
        Assert.DoesNotContain("bale_tonemap_output_depth", none.FFmpegOptions.Keys);
        var removed = FfmpegSource.Configuration(uhd);
        removed.FFmpegOptions.Remove("bale_tonemap");
        Assert.False(FfmpegSource.ApplyStageOutputDepth(removed, uhd, eight));
        Assert.DoesNotContain("bale_tonemap_output_depth", removed.FFmpegOptions.Keys);
    }

    [Fact]
    public void TheRav1gDownscaleAsksRav1gsDisplayPassForTheSameDepth()
    {
        // 4K SDR AV1 on a 1080p display (owner, 2026-11-26: AV1 delivers at display depth): the fork hands
        // bale_tonemap_output_depth=8 to rav1g's display pass, which dithers NV12 itself.
        var route = new PlaybackRouteDecision(true, true, "av1", "opus", 0, 3840, 2160);
        var rav1g = new Rav1gRouteDecision(true, 250, 1920, 1080, ToneMap: false, new Av1SourceFacts(8, 2, 5, 1, 24),
            DownscaleStage: true);
        var eight = new EngineOutputDecision("bgra", "nv12", "console stage writes dithered NV12 (SDR 8-bit display)", 8, "SDR 8-bit display");
        var config = FfmpegSource.Configuration(route, new DebugFfmpegInputTuning(), rav1g);
        Assert.False(config.FFmpegOptions.ContainsKey("bale_tonemap"));
        Assert.True(FfmpegSource.ApplyStageOutputDepth(config, route, eight, rav1gDownscale: true));
        Assert.Equal("8", config.FFmpegOptions["bale_tonemap_output_depth"]);
        // Without the downscale the rav1g mount has no stage: nothing requested.
        var direct = FfmpegSource.Configuration(route, new DebugFfmpegInputTuning(), rav1g with { OutputWidth = null, OutputHeight = null,
            DownscaleStage = false });
        Assert.False(FfmpegSource.ApplyStageOutputDepth(direct, route, eight));
        Assert.DoesNotContain("bale_tonemap_output_depth", direct.FFmpegOptions.Keys);
        // HDR AV1 tone-mapped on an SDR display is the route's ConsoleToneMap stage, as for HEVC/VP9.
        var toneMapRoute = route with { ConsoleToneMap = true };
        var toneMap = FfmpegSource.Configuration(toneMapRoute, new DebugFfmpegInputTuning(), rav1g with { ToneMap = true, DownscaleStage = false });
        Assert.True(FfmpegSource.ApplyStageOutputDepth(toneMap, toneMapRoute, eight));
        Assert.Equal("8", toneMap.FFmpegOptions["bale_tonemap_output_depth"]);
    }

    [Fact]
    public void GuardTrustsTenBitSdrOutputOnlyWithTheToneMappedMark()
    {
        var format = SdrFormat();
        format.Properties.Remove(FfmpegVideoOutputGuard.ToneMapped);
        // A declined stage passes P010 through with BT.709 container tags: never trusted.
        Assert.False(FfmpegVideoOutputGuard.IsSdrOutput(format));
        format.Properties[FfmpegVideoOutputGuard.ToneMapped] = 1u;
        Assert.True(FfmpegVideoOutputGuard.IsSdrOutput(format));
        format.Properties[FfmpegVideoOutputGuard.ToneMapped] = 0u;
        Assert.False(FfmpegVideoOutputGuard.IsSdrOutput(format));
        format.Properties[FfmpegVideoOutputGuard.ToneMapped] = 1u;
        format.Properties[new("5fb0fce9-be5c-4935-a811-ec838f8eed93")] = 15u; // a mark never excuses HDR tags
        Assert.False(FfmpegVideoOutputGuard.IsSdrOutput(format));
    }

    [Fact]
    public void GuardRequiresAllColourAttributesAndKeepsCheckingTheLiveDecoder()
    {
        var format = SdrFormat();
        Assert.True(FfmpegVideoOutputGuard.IsSdrOutput(format));
        foreach (var key in format.Properties.Keys.ToArray())
        {
            var value = format.Properties[key];
            format.Properties.Remove(key);
            Assert.False(FfmpegVideoOutputGuard.IsSdrOutput(format));
            format.Properties[key] = value;
        }
        var source = new FFmpegMediaSource();
        source.VideoStreams.Add(new() { DecoderEngine = DecoderEngine.FFmpegSoftwareDecoder });
        var failures = 0;
        using var guard = new FfmpegVideoOutputGuard(source, () => failures++);
        Assert.Null(source.Source.Request(new VideoStreamDescriptor { EncodingProperties = format }).Sample);
        Assert.Equal(1, failures);
    }

    private static VideoEncodingProperties SdrFormat() => new()
    {
        Subtype = "P010",
        Properties =
        {
            [FfmpegVideoOutputGuard.ToneMapped] = 1u,
            [new("dbfbe4d7-0740-4ee0-8192-850ab0e21935")] = 2u,
            [new("5fb0fce9-be5c-4935-a811-ec838f8eed93")] = 5u,
            [new("3e23d450-2c75-4d25-a00e-b91670d12327")] = 1u,
            [new("c21b8ee5-b956-4071-8daf-325edf5cab11")] = 2u,
        },
    };

    private static PlaybackPlan Plan(string? range) => new()
    {
        PlanId = "plan", PlanAttemptKey = "key", Delivery = "original_http",
        Source = new() { VideoCodec = "hevc", AudioCodec = "aac", Container = "mp4", DynamicRange = range,
            BitDepth = 10, Width = 1920, Height = 1080 },
    };
}
