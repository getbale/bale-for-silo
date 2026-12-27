using System.Text.Json;
using Bale.Core.Api.Models;
using Bale.Core.Detail;
using Bale.Core.Playback;
using static Bale.Core.Tests.PlaybackTestSupport;

namespace Bale.Core.Tests;

public class PlaybackReplanTests
{
    [Theory]
    [InlineData("truehd")]
    [InlineData("eac3")]
    public void UnsupportedMountedAudioWithdrawsItsDecodeClaimsSoPackagingMustConvertIt(string audio)
    {
        var start = Start(new PlaybackSelection(AudioIndex: 1));
        var plan = PlaybackRoutePolicyTests.Plan("original_http", "hevc", audio);
        var failure = new PlaybackAudioSelectionException(decoderUnsupported: true).Failure;
        var request = PlaybackReplan.ForFailure(start, plan, "plan-attempt", [], 1, 42, failure,
            PlaybackRoutePolicy.Decide(plan, false));
        Assert.DoesNotContain(audio, request.ClientCapabilities.CodecsAudio);
        Assert.All(request.ClientPlaybackContext.Deliveries.Values, delivery => Assert.DoesNotContain(audio, delivery.AudioDecodeCodecs));
        Assert.Contains("aac", request.ClientCapabilities.CodecsAudio);
        Assert.Contains("hevc", request.ClientCapabilities.CodecsVideo);
        PlaybackProbe.AssertSame(start.ClientCapabilities.VideoDecode, request.ClientCapabilities.VideoDecode);
        PlaybackProbe.AssertSame(start.ClientCapabilities.AudioPassthrough, request.ClientCapabilities.AudioPassthrough);
        Assert.Contains(audio, start.ClientCapabilities.CodecsAudio);
        Assert.Equal(PlaybackAudioSelectionException.Classification, request.Failure!.Classification);
        using var json = JsonDocument.Parse(JsonSerializer.Serialize(request, PlaybackJson.Default.PlaybackReplanRequestV3));
        Assert.False(json.RootElement.GetProperty("failure").TryGetProperty("audio_decoder_unsupported", out _));
    }

    [Theory]
    [InlineData("av1", "truehd", "mkv")]
    [InlineData("hevc", "eac3", "mp4")]
    public void AudioSelectionFailureRequestsPackagedAudioWithoutBlamingOrExpandingDecoderCapabilities(string video, string audio, string container)
    {
        var start = Start(new PlaybackSelection(AudioIndex: 1, SubtitleIndex: 2));
        var plan = PlaybackRoutePolicyTests.Plan("original_http", video, audio);
        plan.Source!.Container = container;
        plan.SelectedTracks!.Subtitle = new TrackIdentity { Id = "subtitle", Index = 2 };
        var request = PlaybackReplan.ForFailure(start, plan, "plan-attempt", ["prior"], 1, 42,
            new(PlaybackAudioSelectionException.Classification), PlaybackRoutePolicy.Decide(plan, false));
        Assert.Equal("failure_recovery", request.Operation);
        Assert.Equal(PlaybackAudioSelectionException.Classification, request.Failure!.Classification);
        Assert.Equal(new[] { "prior", "attempt-key" }, request.AttemptedPlanKeys);
        Assert.Equal("plan", request.FailedPlanId);
        Assert.Equal("plan-attempt", request.PlanAttemptId);
        Assert.Equal(1, request.AttemptCount);
        Assert.Equal(42, request.PositionSeconds);
        Assert.Equal(new PlaybackTrackIdentityV3("audio-3", 3), request.SelectedTracks.Audio);
        Assert.Equal(new PlaybackTrackIdentityV3("subtitle", 2), request.SelectedTracks.Subtitle);
        PlaybackProbe.AssertSame(start.ClientCapabilities, request.ClientCapabilities);
        PlaybackProbe.AssertSame(start.ClientFeatures, request.ClientFeatures);
        var original = request.ClientPlaybackContext.Deliveries["original_http"];
        Assert.False(original.Enabled);
        Assert.False(original.SupportedOnDevice);
        Assert.Equal(PlaybackAudioSelectionException.Classification, original.FailureReason);
        Assert.DoesNotContain(PlaybackProtocol.ClientSelectedAudioTrackClaim, original.ValidatedClaims);
        PlaybackProbe.AssertSame(start.ClientPlaybackContext.Deliveries["hls"], request.ClientPlaybackContext.Deliveries["hls"]);
        PlaybackProbe.AssertSame(start.ClientPlaybackContext.Deliveries["progressive"], request.ClientPlaybackContext.Deliveries["progressive"]);
        Assert.True(start.ClientPlaybackContext.Deliveries["original_http"].Enabled);
        Assert.Contains(PlaybackProtocol.ClientSelectedAudioTrackClaim, start.ClientPlaybackContext.Deliveries["original_http"].ValidatedClaims);
        using var json = JsonDocument.Parse(JsonSerializer.Serialize(request, PlaybackJson.Default.PlaybackReplanRequestV3));
        Assert.Equal("audio_track_selection_failed", json.RootElement.GetProperty("failure").GetProperty("classification").GetString());
        Assert.False(json.RootElement.GetProperty("client_playback_context").GetProperty("deliveries").GetProperty("original_http").GetProperty("enabled").GetBoolean());
    }

    private static PlaybackPlan Plan() => new()
    {
        PlanId = "failed-plan", PlanAttemptKey = "opaque-key",
        SelectedTracks = new SelectedTracks
        {
            Audio = new TrackIdentity { Id = "selected-audio", Index = 7 },
            Subtitle = new TrackIdentity { Id = "selected-subtitle", Index = 8 },
        },
    };

    [Fact]
    public void FailureRecoveryEchoesTheAttemptContextAndNetworkPreferences()
    {
        var start = Start(new PlaybackSelection(AudioIndex: 1, SubtitleIndex: 2)) with
        {
            QualityPreference = "1080p", Metered = true, BandwidthCapKbps = 5000,
        };
        var failure = PlaybackReplan.Classify(unchecked((int)0xC00D5212), true, false);
        var request = PlaybackReplan.ForFailure(start, Plan(), "plan-attempt", ["prior"], 2, 123.5, failure);
        Assert.Equal(start.PlaybackAttemptId, request.PlaybackAttemptId);
        Assert.True(Guid.TryParse(request.ReplanRequestId, out _));
        Assert.Equal("failed-plan", request.FailedPlanId);
        Assert.Equal("plan-attempt", request.PlanAttemptId);
        Assert.Equal("opaque-key", request.PlanAttemptKey);
        Assert.Equal(new[] { "prior", "opaque-key" }, request.AttemptedPlanKeys);
        Assert.Equal(2, request.AttemptCount);
        Assert.Equal(123.5, request.PositionSeconds);
        Assert.Equal(new PlaybackTrackIdentityV3("selected-audio", 7), request.SelectedTracks.Audio);
        Assert.Equal(new PlaybackTrackIdentityV3("selected-subtitle", 8), request.SelectedTracks.Subtitle);
        PlaybackProbe.AssertSame(start.ClientFeatures, request.ClientFeatures);
        PlaybackProbe.AssertSame(start.ClientCapabilities, request.ClientCapabilities);
        PlaybackProbe.AssertSame(start.ClientPlaybackContext, request.ClientPlaybackContext);
        Assert.Equal("failure_recovery", request.Operation);
        Assert.Equal(new PlaybackSentFailure(failure.Classification, failure.Message), request.Failure);
        Assert.Equal("1080p", request.QualityPreference);
        Assert.True(request.Metered);
        Assert.Equal(5000, request.BandwidthCapKbps);
        Assert.Equal(3, request.ProtocolVersion);
    }

    [Fact]
    public void EveryRecoveryGetsANewRequestIdAndDistinctNonblankAttemptKeys()
    {
        var first = PlaybackReplan.ForFailure(Start(), Plan(), "attempt", ["", "prior", " ", "prior", "opaque-key"], 1, 0, new("player_failure"));
        var second = PlaybackReplan.ForFailure(Start(), Plan(), "attempt", [], 1, 0, new("player_failure"));
        Assert.Equal(new[] { "prior", "opaque-key" }, first.AttemptedPlanKeys);
        Assert.Equal(new[] { "opaque-key" }, second.AttemptedPlanKeys);
        Assert.NotEqual(first.ReplanRequestId, second.ReplanRequestId);
    }

    [Theory]
    [InlineData(-5)]
    [InlineData(double.NaN)]
    [InlineData(double.PositiveInfinity)]
    [InlineData(double.NegativeInfinity)]
    public void InvalidPositionsBecomeZero(double position)
    {
        var request = PlaybackReplan.ForFailure(Start(), Plan(), "attempt", [], 1, position, new("player_failure"));
        Assert.Equal(0, request.PositionSeconds);
    }

    [Fact]
    public void MissingPlanTracksFallBackToTheStartRequest()
    {
        var start = Start(new PlaybackSelection(AudioIndex: 1, SubtitleIndex: 3));
        var plan = Plan();
        plan.SelectedTracks = null;
        var request = PlaybackReplan.ForFailure(start, plan, "attempt", [], 1, 0, new("player_failure"));
        Assert.Equal(new PlaybackTrackIdentityV3(start.AudioTrackId!, 1), request.SelectedTracks.Audio);
        Assert.Equal(new PlaybackTrackIdentityV3(start.SubtitleTrackId!, 3), request.SelectedTracks.Subtitle);
    }

    [Fact]
    public void MissingTrackFieldsFallBackIndividually()
    {
        var start = Start(new PlaybackSelection(AudioIndex: 1, SubtitleIndex: 3));
        var plan = Plan();
        plan.SelectedTracks = new SelectedTracks { Audio = new TrackIdentity(), Subtitle = new TrackIdentity() };
        var request = PlaybackReplan.ForFailure(start, plan, "attempt", [], 1, 0, new("player_failure"));
        Assert.Equal(new PlaybackTrackIdentityV3(start.AudioTrackId!, 1), request.SelectedTracks.Audio);
        Assert.Equal(new PlaybackTrackIdentityV3(start.SubtitleTrackId!, 3), request.SelectedTracks.Subtitle);
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void NegativeSubtitleIndexMeansNoneWhetherFromPlanOrStart(bool fromPlan)
    {
        var plan = Plan();
        var start = Start(new PlaybackSelection(AudioIndex: 1, SubtitleIndex: 3));
        if (fromPlan) plan.SelectedTracks!.Subtitle!.Index = -1;
        else
        {
            plan.SelectedTracks!.Subtitle = null;
            start = start with { SubtitleTrackId = "ignored", SubtitleTrackIndex = -1 };
        }
        var request = PlaybackReplan.ForFailure(start, plan, "attempt", [], 1, 0, new("player_failure"));
        Assert.Null(request.SelectedTracks.Subtitle);
    }

    [Fact]
    public void MissingTracksRemainAbsent()
    {
        var plan = Plan();
        plan.SelectedTracks = null;
        var request = PlaybackReplan.ForFailure(Start(), plan, "attempt", [], 1, 0, new("player_failure"));
        Assert.Null(request.SelectedTracks.Audio);
        Assert.Null(request.SelectedTracks.Subtitle);
    }

    [Theory]
    [InlineData(null, "key")]
    [InlineData("", "key")]
    [InlineData("  ", "key")]
    [InlineData("plan", null)]
    [InlineData("plan", "")]
    [InlineData("plan", "  ")]
    public void MissingPlanIdentityIsRejected(string? id, string? key)
    {
        var plan = Plan();
        plan.PlanId = id;
        plan.PlanAttemptKey = key;
        var error = Assert.Throws<InvalidDataException>(() => PlaybackReplan.ForFailure(Start(), plan, "attempt", [], 1, 0, new("player_failure")));
        Assert.Equal("The playback plan has no recovery identity.", error.Message);
    }

    [Theory]
    [InlineData(unchecked((int)0xC00D5212), true, false, "decoder_failure", "MediaFailed 0xC00D5212")]
    [InlineData(42, true, true, "decoder_failure", "MediaFailed 0x0000002A")]
    [InlineData(42, false, true, "http_failure", "MediaFailed 0x0000002A")]
    [InlineData(42, false, false, "player_failure", "MediaFailed 0x0000002A")]
    [InlineData(null, false, false, "player_failure", "MediaFailed")]
    public void FailureClassificationUsesOnlyNonSensitivePlayerEvidence(int? hresult, bool decoder, bool network, string classification, string message)
    {
        var failure = PlaybackReplan.Classify(hresult, decoder, network);
        Assert.Equal(classification, failure.Classification);
        Assert.Equal(message, failure.Message);
        Assert.Null(failure.DecoderName);
    }

    [Theory]
    [InlineData("av1", "eac3", true, false)]
    [InlineData("hevc", "dts", false, true)]
    [InlineData("av1", "truehd", true, true)]
    public void FfmpegFailureRemovesOnlyTheTriggeringClaimsAndRequestsServerAdaptation(string video, string audio, bool dropAv1, bool dropAudio)
    {
        var start = Start();
        var plan = PlaybackRoutePolicyTests.Plan("original_http", video, audio);
        var route = PlaybackRoutePolicy.Decide(plan, false);
        var request = PlaybackReplan.ForFailure(start, plan, "plan-attempt", [], 1, 42,
            PlaybackReplan.Classify(unchecked((int)0xC00D5212), false, false), route);
        Assert.Equal(!dropAv1, request.ClientCapabilities.CodecsVideo.Contains("av1"));
        Assert.Equal(!dropAv1, request.ClientCapabilities.VideoDecode.Any(decode => decode.Codec == "av1"));
        Assert.Equal(!dropAv1, request.ClientFeatures.Contains(PlaybackProtocol.SoftwareVideoDecodeFeature));
        Assert.Equal(!dropAudio, request.ClientCapabilities.CodecsAudio.Contains(audio));
        foreach (var delivery in request.ClientPlaybackContext.Deliveries.Where(pair => pair.Key != "hls").Select(pair => pair.Value))
        {
            Assert.Equal(!dropAv1, delivery.VideoCodecs.Contains("av1"));
            Assert.Equal(!dropAudio, delivery.AudioDecodeCodecs.Contains(audio));
        }
        Assert.Contains("hevc", request.ClientCapabilities.CodecsVideo);
        Assert.Contains("aac", request.ClientCapabilities.CodecsAudio);
        Assert.Contains("flac", request.ClientCapabilities.CodecsAudio);
        Assert.Equal("decoder_failure", request.Failure!.Classification);
        Assert.Equal("FFmpegInteropX", request.Failure.DecoderName);
        Assert.Contains("server transcode required", request.Failure.Message);
        Assert.Contains("0xC00D5212", request.Failure.Message);
        Assert.Equal(3, request.SelectedTracks.Audio!.Index);
        Assert.Equal(42, request.PositionSeconds);
        Assert.Equal("plan-attempt", request.PlanAttemptId);
        // Recovery must not mutate the baseline or the original request shared by Retry.
        Assert.Contains("av1", start.ClientCapabilities.CodecsVideo);
        Assert.Contains(audio, start.ClientCapabilities.CodecsAudio);
        Assert.Contains("av1", ConsoleEvidence.Default.VideoCodecs);
        using var json = JsonDocument.Parse(JsonSerializer.Serialize(request, PlaybackJson.Default.PlaybackReplanRequestV3));
        Assert.Equal(!dropAv1, json.RootElement.GetProperty("client_features").EnumerateArray()
            .Any(feature => feature.GetString() == PlaybackProtocol.SoftwareVideoDecodeFeature));
    }

    [Theory]
    [InlineData(unchecked((int)0xC00D36B4))] // MF_E_UNSUPPORTED_FORMAT: rav1g declined a 4K open.
    [InlineData(unchecked((int)0x80042B23))] // rav1g stream failure after opening.
    public void Rav1g4KFailureReplansWithoutReclaiming4KAv1(int hresult)
    {
        var baseline = Start();
        var raised = ConsoleEvidence.Default with { VideoDecode = ConsoleEvidence.BuildVideoDecode(rav1g: true) };
        var start = baseline with { ClientCapabilities = baseline.ClientCapabilities with { VideoDecode = raised.VideoDecode } };
        Assert.Contains(start.ClientCapabilities.VideoDecode, entry => entry.Codec == "av1" && entry.MaxHeight == 2160);
        var plan = PlaybackRoutePolicyTests.Plan("original_http", "av1", "eac3");
        plan.Source!.Width = 3840;
        plan.Source.Height = 2160;
        var route = PlaybackRoutePolicy.Decide(plan, false);
        Assert.False(Rav1gPolicy.RemountOnDav1d(true, true, false, false, false, false, route.VideoHeight));
        var request = PlaybackReplan.ForFailure(start, plan, "mount", [], 1, 42,
            PlaybackReplan.Classify(hresult, false, false), route);
        // Recovery reuses and filters the start request; it never rebuilds debug capabilities.
        Assert.DoesNotContain("av1", request.ClientCapabilities.CodecsVideo);
        Assert.DoesNotContain(request.ClientCapabilities.VideoDecode, entry => entry.Codec == "av1");
        Assert.All(request.ClientPlaybackContext.Deliveries.Values, delivery => Assert.DoesNotContain("av1", delivery.VideoCodecs));
        Assert.Contains("server transcode required", request.Failure!.Message);
        Assert.Contains(start.ClientCapabilities.VideoDecode, entry => entry.Codec == "av1" && entry.MaxHeight == 2160);
    }

    [Fact]
    public void SystemFailuresDoNotWithdrawWorkingFfmpegClaims()
    {
        var start = Start();
        var plan = PlaybackRoutePolicyTests.Plan("original_http", "hevc", "eac3");
        var request = PlaybackReplan.ForFailure(start, plan, "attempt", [], 1, 0,
            PlaybackReplan.Classify(1, false, true), PlaybackRoutePolicy.Decide(plan, false, ffmpegEnabled: false));
        PlaybackProbe.AssertSame(start.ClientCapabilities, request.ClientCapabilities);
        PlaybackProbe.AssertSame(start.ClientFeatures, request.ClientFeatures);
        Assert.Equal("http_failure", request.Failure!.Classification);
    }

    [Fact]
    public void HdrOutputFailureWithdrawsEveryHdrClaimWithoutDroppingCodecsOrRecoveryContext()
    {
        var hdr = new HdrCapabilities { Hdr10 = true, Hdr10Plus = true, Hlg = true, DolbyVisionProfiles = [5] };
        var device = ConsoleEvidence.Default with { Hdr = hdr, DisplayHdrEvidence = "exact" };
        var start = PlaybackStartBuilder.Build("file", "profile", "attempt", 123.5,
            new PlaybackSelection(AudioIndex: 1, SubtitleIndex: 2), device, Identity) with
        {
            QualityPreference = "1080p", Metered = true, BandwidthCapKbps = 5000,
        };
        var request = PlaybackReplan.ForHdrOutputFailure(start, Plan(), "plan-attempt", ["prior"], 1, 123.5);
        Assert.False(request.ClientCapabilities.Hdr);
        AssertNoHdr(request.ClientCapabilities.HdrDetails);
        AssertNoHdr(request.ClientPlaybackContext.Output.HdrDetails);
        AssertNoHdr(request.ClientPlaybackContext.Output.Display!.HdrTypes);
        Assert.Equal("unknown", request.ClientPlaybackContext.Output.Display.HdrEvidence);
        Assert.All(request.ClientPlaybackContext.Deliveries.Values, delivery => AssertNoHdr(delivery.HdrDetails));
        PlaybackProbe.AssertSame(start.ClientCapabilities.CodecsVideo, request.ClientCapabilities.CodecsVideo);
        PlaybackProbe.AssertSame(start.ClientCapabilities.VideoDecode, request.ClientCapabilities.VideoDecode);
        PlaybackProbe.AssertSame(start.ClientCapabilities.CodecsAudio, request.ClientCapabilities.CodecsAudio);
        PlaybackProbe.AssertSame(start.ClientFeatures, request.ClientFeatures);
        PlaybackProbe.AssertSame(start.ClientPlaybackContext.Output.AudioPassthrough, request.ClientPlaybackContext.Output.AudioPassthrough);
        Assert.Equal("failed-plan", request.FailedPlanId);
        Assert.Equal("plan-attempt", request.PlanAttemptId);
        Assert.Equal(new[] { "prior", "opaque-key" }, request.AttemptedPlanKeys);
        Assert.Equal(start.PlaybackAttemptId, request.PlaybackAttemptId);
        Assert.Equal(123.5, request.PositionSeconds);
        Assert.Equal(new PlaybackTrackIdentityV3("selected-audio", 7), request.SelectedTracks.Audio);
        Assert.Equal(new PlaybackTrackIdentityV3("selected-subtitle", 8), request.SelectedTracks.Subtitle);
        Assert.Equal("1080p", request.QualityPreference);
        Assert.True(request.Metered);
        Assert.Equal(5000, request.BandwidthCapKbps);
        Assert.Equal("failure_recovery", request.Operation);
        Assert.Equal("player_failure", request.Failure!.Classification);
        Assert.Equal("HDR output switch failed; server tone mapping required.", request.Failure.Message);
        // The device baseline and admitted request remain immutable for other sessions / Retry.
        Assert.True(start.ClientCapabilities.Hdr);
        PlaybackProbe.AssertSame(hdr, start.ClientPlaybackContext.Output.Display!.HdrTypes);
        Assert.Equal("exact", start.ClientPlaybackContext.Output.Display.HdrEvidence);
        Assert.All(start.ClientPlaybackContext.Deliveries.Values, delivery => PlaybackProbe.AssertSame(hdr, delivery.HdrDetails));
        using var json = JsonDocument.Parse(JsonSerializer.Serialize(request, PlaybackJson.Default.PlaybackReplanRequestV3));
        var body = json.RootElement;
        Assert.False(body.GetProperty("client_capabilities").GetProperty("hdr").GetBoolean());
        Assert.False(body.GetProperty("client_capabilities").GetProperty("hdr_details").GetProperty("hdr10").GetBoolean());
        var output = body.GetProperty("client_playback_context").GetProperty("output");
        Assert.False(output.GetProperty("hdr_details").GetProperty("hdr10").GetBoolean());
        Assert.Equal("unknown", output.GetProperty("display").GetProperty("hdr_evidence").GetString());
        Assert.False(output.GetProperty("display").GetProperty("hdr_types").GetProperty("hdr10").GetBoolean());
        foreach (var delivery in body.GetProperty("client_playback_context").GetProperty("deliveries").EnumerateObject())
            Assert.False(delivery.Value.GetProperty("hdr_details").GetProperty("hdr10").GetBoolean());

        static void AssertNoHdr(HdrCapabilities capabilities)
        {
            Assert.False(capabilities.Hdr10);
            Assert.False(capabilities.Hdr10Plus);
            Assert.False(capabilities.Hlg);
            Assert.Empty(capabilities.DolbyVisionProfiles);
        }
    }

    [Fact]
    public void RecoverySerializationKeepsTheV3SnakeCaseContract()
    {
        var request = PlaybackReplan.ForFailure(Start(), Plan(), "plan-attempt", ["prior"], 1, 40,
            PlaybackReplan.Classify(null, false, true));
        using var json = JsonDocument.Parse(JsonSerializer.Serialize(request, PlaybackJson.Default.PlaybackReplanRequestV3));
        var body = json.RootElement;
        Assert.Equal("failure_recovery", body.GetProperty("operation").GetString());
        Assert.Equal("http_failure", body.GetProperty("failure").GetProperty("classification").GetString());
        Assert.Equal(new[] { "prior", "opaque-key" }, body.GetProperty("attempted_plan_keys").EnumerateArray().Select(key => key.GetString()));
        var tracks = body.GetProperty("selected_tracks");
        Assert.Equal("selected-audio", tracks.GetProperty("audio").GetProperty("id").GetString());
        Assert.Equal(7, tracks.GetProperty("audio").GetProperty("index").GetInt32());
        Assert.Equal("selected-subtitle", tracks.GetProperty("subtitle").GetProperty("id").GetString());
        Assert.Equal(8, tracks.GetProperty("subtitle").GetProperty("index").GetInt32());
        Assert.False(body.TryGetProperty("selectedTracks", out _));
        Assert.False(body.TryGetProperty("attemptedPlanKeys", out _));
        Assert.True(body.TryGetProperty("client_playback_context", out _));
        Assert.True(body.TryGetProperty("client_capabilities", out _));
    }
}
