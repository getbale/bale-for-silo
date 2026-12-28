using System.Net;
using System.Text.Json;
using Bale.Core.Api.Models;
using Bale.Core.Playback;
using Bale.Xbox.Services;
using static Bale.Core.Tests.PlaybackMediaTestSupport;
using static Bale.Core.Tests.PlaybackTestSupport;

namespace Bale.Core.Tests;

/// <summary>server_remux_progressive: request claims and replans (its stream: RustProgressiveStreamTests).</summary>
public class PlaybackProgressiveTests
{
    private static PlaybackPlan ProgressivePlan(double source = 120, double origin = 118) => new()
    {
        Delivery = PlaybackProgressive.Delivery,
        Stream = new StreamV3
        {
            Url = $"/api/v2/stream/session?seek={origin}&remux_range=refuse",
            Protocol = "http_progressive", MimeType = "video/mp4", Container = "mp4",
        },
        Source = new PlaybackSource { DurationSeconds = 1800, VideoCodec = "hevc", AudioCodec = "truehd", Container = "m2ts" },
        EffectiveRecipe = new EffectiveRecipe { VideoCodec = "hevc", AudioCodec = "aac" },
        Timeline = Timeline(source, origin),
    };

    // silo-server playback_v3.go configureCopyRemuxTimelineV3.
    private static TimelineV3 Timeline(double source, double origin) => new()
    {
        SourceStartSeconds = source, PlayerStartSeconds = Math.Max(0, source - origin), StreamOriginSeconds = origin,
        TimelineOffsetSeconds = origin, SeekWindowStartSeconds = origin, CanSeekAnywhere = false,
    };

    private static IEnumerable<string?> Strings(JsonElement array) => array.EnumerateArray().Select(element => element.GetString());

    [Fact]
    public async Task StartEnablesProgressiveWithItsRangeRefusalFeatureAndHonestMp4Claims()
    {
        var stub = new StubHandler().Enqueue(Capabilities).Enqueue(HttpStatusCode.Created, Decision);
        using var server = new HandlerServer(stub);
        using var client = Create(server);
        // A full hardware probe adds VP9/VC-1/MPEG-2; FFmpeg's demuxer reads them from the package too.
        var device = ConsoleEvidence.ForHardware(new HardwareDecodeLimits(new(3840, 2160), new(3840, 2160), new(3840, 2160),
            new(3840, 2160), new(3840, 2160), new(1920, 1080), new(1920, 1080)));
        var start = PlaybackStartBuilder.Build("file", "profile", "attempt", 0, new(), device, Identity);
        await client.Playback.StartAsync(start, new Installation());
        using var json = JsonDocument.Parse(stub.RequestBodies[1]!);
        var deliveries = json.RootElement.GetProperty("client_playback_context").GetProperty("deliveries");
        var progressive = deliveries.GetProperty("progressive");
        Assert.True(progressive.GetProperty("enabled").GetBoolean());
        Assert.True(progressive.GetProperty("supported_on_device").GetBoolean());
        Assert.False(progressive.TryGetProperty("failure_reason", out var reason) && reason.ValueKind == JsonValueKind.String);
        Assert.Equal(new[] { "progressive_range_refusal_v1" }, Strings(progressive.GetProperty("features")));
        Assert.Empty(Strings(deliveries.GetProperty("original_http").GetProperty("features")));
        Assert.Empty(Strings(deliveries.GetProperty("hls").GetProperty("features")));
        // candidate_routes_v3.go writes fragmented MP4 only.
        Assert.Equal(new[] { "mp4" }, Strings(progressive.GetProperty("containers")));
        var video = Strings(progressive.GetProperty("video_codecs")).ToArray();
        var originalVideo = Strings(deliveries.GetProperty("original_http").GetProperty("video_codecs")).ToArray();
        Assert.Equal(ConsoleEvidence.Default.VideoCodecs.Order(), originalVideo.Order());
        // Packages carry only the codecs verified there; the newly declared ones stay on the original.
        Assert.Equal(new[] { "h264", "hevc", "vp9", "vc1", "mpeg2video", "av1", "mpeg4" }.Order(), video.Order());
        // HLS through FFmpeg: the same codecs except AV1, which waits for the owner's GPU decoder.
        Assert.Equal(video.Where(codec => codec != "av1").Order(), Strings(deliveries.GetProperty("hls").GetProperty("video_codecs")).Order());
        // TrueHD, DTS and PCM are not plain MP4 copies: the server converts them to AAC instead.
        var audio = Strings(progressive.GetProperty("audio_decode_codecs")).ToArray();
        Assert.Equal(new[] { "aac", "ac3", "eac3", "mp3", "flac", "opus", "alac" }, audio);
        Assert.DoesNotContain("truehd", audio);
        Assert.DoesNotContain("dts", audio);
        Assert.Empty(progressive.GetProperty("validated_claims").EnumerateArray());
        Assert.Empty(progressive.GetProperty("transformations").EnumerateArray());
        Assert.Empty(progressive.GetProperty("subtitles").GetProperty("native_embedded").EnumerateArray());
        // PGS .sup windows follow source time on progressive just as on HLS.
        Assert.True(progressive.GetProperty("subtitles").GetProperty("embedded_bitmap").GetBoolean());
    }

    [Fact]
    public void WindowsHlsClaimsOnlyH264AndHevc()
    {
        var probed = ConsoleEvidence.ForHardware(new HardwareDecodeLimits(new(3840, 2160), new(3840, 2160), new(3840, 2160),
            new(3840, 2160), new(3840, 2160), new(1920, 1080), new(1920, 1080)));
        Assert.True(probed.HlsFfmpegSupported);
        var start = PlaybackStartBuilder.Build("file", "profile", "attempt", 0, new(), probed with { HlsFfmpegSupported = false }, Identity);
        Assert.Equal(new[] { "h264", "hevc" }, start.ClientPlaybackContext.Deliveries["hls"].VideoCodecs);
    }

    [Fact]
    public void SeekReplanKeepsProgressiveAndItsFeatureButFailureRecoveryWithdrawsIt()
    {
        var start = Start(new(AudioIndex: 1), 120);
        var plan = ProgressivePlan();
        plan.PlanId = "plan";
        plan.PlanAttemptKey = "key";
        var seek = PlaybackReplan.ForSeek(start, plan, "mount", [], 1, 300);
        Assert.Equal("seek_reanchor", seek.Operation);
        PlaybackProbe.AssertSame(start.ClientPlaybackContext.Deliveries["progressive"], seek.ClientPlaybackContext.Deliveries["progressive"]);
        Assert.Contains("progressive_range_refusal_v1", seek.ClientPlaybackContext.Deliveries["progressive"].Features);
        Assert.Empty(seek.AttemptedPlanKeys);

        var failure = PlaybackReplan.ForFailure(start, plan, "mount", [], 1, 300, new("player_failure", "MediaFailed"));
        Assert.Equal("failure_recovery", failure.Operation);
        Assert.Equal(new[] { "key" }, failure.AttemptedPlanKeys);
        var withdrawn = failure.ClientPlaybackContext.Deliveries["progressive"];
        Assert.False(withdrawn.Enabled);
        Assert.False(withdrawn.SupportedOnDevice);
        Assert.Equal("progressive_executor_failed", withdrawn.FailureReason);
        // HLS (and the original) carry the replacement exactly as before progressive existed.
        var hls = failure.ClientPlaybackContext.Deliveries["hls"];
        Assert.True(hls.Enabled);
        Assert.Equal(start.ClientPlaybackContext.Deliveries["hls"].VideoCodecs, hls.VideoCodecs);
        Assert.Equal(start.ClientPlaybackContext.Deliveries["hls"].AudioDecodeCodecs, hls.AudioDecodeCodecs);
        Assert.True(failure.ClientPlaybackContext.Deliveries["original_http"].Enabled);

        // A failed non-progressive plan leaves progressive available to the replacement.
        var original = ProgressivePlan();
        original.Delivery = "original_http";
        original.PlanId = "plan";
        original.PlanAttemptKey = "key";
        var other = PlaybackReplan.ForFailure(start, original, "mount", [], 1, 300, new("player_failure", "MediaFailed"));
        Assert.True(other.ClientPlaybackContext.Deliveries["progressive"].Enabled);
    }

    [Fact]
    public void DebugProgressiveModeKeepsOnlyTheProgressiveDelivery()
    {
        var previous = DebugPlaybackDelivery.Mode;
        try
        {
            Assert.True(DebugPlaybackDelivery.TrySet("progressive"));
            Assert.Equal("progressive", DebugPlaybackDelivery.Mode);
            Assert.False(DebugPlaybackDelivery.TrySet("Progressive"));
            Assert.Equal("progressive", DebugPlaybackDelivery.Mode);
        }
        finally { DebugPlaybackDelivery.TrySet(previous); }
        var start = Start(new(AudioIndex: 1), 0);
        var forced = PlaybackStartBuilder.Forced("progressive", start);
        foreach (var pair in start.ClientPlaybackContext.Deliveries)
        {
            var actual = forced.ClientPlaybackContext.Deliveries[pair.Key];
            if (pair.Key == "progressive") PlaybackProbe.AssertSame(pair.Value, actual);
            else PlaybackProbe.AssertSame(pair.Value with { Enabled = false, SupportedOnDevice = false }, actual);
        }
        PlaybackProbe.AssertSame(start with { ClientPlaybackContext = forced.ClientPlaybackContext }, forced);
    }

    [Theory]
    [InlineData("/api/v2/stream/session?seek=118.5&remux_range=refuse", true)]
    [InlineData("/api/v2/stream/session?remux_range=refuse&st=token", true)]
    [InlineData("/api/v2/stream/session?remux_range=allow", false)]
    [InlineData("/api/v2/stream/session?remux_range=refuse&remux_range=refuse", false)]
    [InlineData("/api/v2/stream/session?remux_range=", false)]
    public void PlanUrlsMayCarryTheRangeRefusalMarkerOnce(string url, bool allowed)
    {
        var server = new Uri("https://silo.example.com");
        Assert.Equal(allowed, PlaybackMediaUrl.Resolve(url, server) is not null);
    }
}
