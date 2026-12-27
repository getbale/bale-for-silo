using System.Net;
using System.Text.Json;
using Bale.Core.Api.Models;
using Bale.Core.Detail;
using Bale.Core.Playback;
using static Bale.Core.Tests.PlaybackTestSupport;

namespace Bale.Core.Tests;

public class PlaybackStartTests
{
    [Fact]
    public async Task StartUsesV2SnakeCaseStringIdsAndTheAuthenticatedConnection()
    {
        var stub = new StubHandler().Enqueue(Capabilities).Enqueue(HttpStatusCode.Created, Decision);
        using var server = new HandlerServer(stub);
        using var client = Create(server);

        var response = await client.Playback.StartAsync(Start(position: 12.5), new Installation());

        Assert.Equal("session", response.SessionId);
        Assert.Equal(new[] { HttpMethod.Get, HttpMethod.Post }, stub.Requests.Select(request => request.Method));
        Assert.Equal("/api/v2/playback/start", stub.Requests[1].RequestUri!.AbsolutePath);
        Assert.All(stub.Requests, request =>
        {
            Assert.Equal("Bearer test-access", request.Headers.Authorization!.ToString());
            Assert.Equal("profile", Assert.Single(request.Headers.GetValues("X-Profile-Id")));
            Assert.Equal("test-profile-proof", Assert.Single(request.Headers.GetValues("X-Profile-Token")));
            Assert.Equal("device", Assert.Single(request.Headers.GetValues("X-Silo-Device-Id")));
            Assert.Equal("device", Assert.Single(request.Headers.GetValues("X-Device-ID")));
        });
        using var json = JsonDocument.Parse(stub.RequestBodies[1]!);
        var body = json.RootElement;
        Assert.Equal(3, body.GetProperty("protocol_version").GetInt32());
        Assert.Equal("file", body.GetProperty("file_id").GetString());
        Assert.Equal("profile", body.GetProperty("profile_id").GetString());
        Assert.Equal("attempt-id", body.GetProperty("playback_attempt_id").GetString());
        Assert.Equal("installation", body.GetProperty("installation_id").GetString());
        Assert.Equal(12.5, body.GetProperty("start_position").GetDouble());
        Assert.Equal("auto", body.GetProperty("quality_preference").GetString());
        Assert.Equal("preserve", body.GetProperty("subtitle_fidelity_preference").GetString());
        Assert.Equal("server", body.GetProperty("progress_persistence").GetString());
        Assert.False(body.GetProperty("metered").GetBoolean());
        Assert.False(body.TryGetProperty("allow_alternate_versions", out _));
        Assert.False(body.TryGetProperty("fileId", out _));
        Assert.Equal(new[] { "playback_plan_v3", "client_video_transformations_v1", "device_quirks_v1", "seek_reanchor_v1", "direct_stream_resume_v1", "header_authenticated_media_v1", "paused_timeout_v1", "embedded_subtitles_v1", "software_video_decode_v1" },
            body.GetProperty("client_features").EnumerateArray().Select(value => value.GetString()));
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public async Task OriginalSubRipIsRequestedOnlyFromAServerThatOffersIt(bool offered)
    {
        var capabilities = offered
            ? Capabilities.Replace("\"sequenced_progress_v1\"", "\"sequenced_progress_v1\",\"subrip_sidecar_v1\"")
            : Capabilities;
        var stub = new StubHandler().Enqueue(capabilities).Enqueue(HttpStatusCode.Created, Decision);
        using var server = new HandlerServer(stub);
        using var client = Create(server);
        var start = Start();

        await client.Playback.StartAsync(start, new Installation());

        using var json = JsonDocument.Parse(stub.RequestBodies[1]!);
        var features = json.RootElement.GetProperty("client_features").EnumerateArray().Select(value => value.GetString()).ToArray();
        Assert.Equal(offered, features.Contains("subrip_sidecar_v1"));
        // In-playlist subtitle renditions are never requested: AdaptiveMediaSource would not draw them.
        Assert.DoesNotContain(features, feature => feature!.StartsWith("hls_subtitle_renditions", StringComparison.Ordinal));
        // The caller's request, which later replans reuse, is untouched: the server keeps the choice.
        Assert.DoesNotContain("subrip_sidecar_v1", start.ClientFeatures);
    }

    [Fact]
    public void EmbeddedSubtitlesFeatureFollowsTheOriginalHttpClaim()
    {
        Assert.Contains("embedded_subtitles_v1", Start().ClientFeatures);
        var none = PlaybackStartBuilder.Build("file", "profile", "attempt-id", 0, PlaybackSelection.Auto,
            ConsoleEvidence.Default with { Subtitles = ConsoleEvidence.Default.Subtitles with { NativeEmbedded = [] } }, Identity);
        Assert.DoesNotContain("embedded_subtitles_v1", none.ClientFeatures);
        Assert.All(none.ClientPlaybackContext.Deliveries.Values, delivery => Assert.Empty(delivery.Subtitles.NativeEmbedded));
        var deliveries = Start().ClientPlaybackContext.Deliveries;
        Assert.Single(deliveries["original_http"].Subtitles.NativeEmbedded);
        Assert.Empty(deliveries["progressive"].Subtitles.NativeEmbedded);
        Assert.Empty(deliveries["hls"].Subtitles.NativeEmbedded);
    }

    [Fact]
    public void PgsSidecarsFollowPackagedDeliveriesWithoutChangingNativeOriginalSubtitles()
    {
        var device = ConsoleEvidence.Default with { ProgressiveSupported = true };
        var start = PlaybackStartBuilder.Build("file", "profile", "attempt", 0, PlaybackSelection.Auto, device, Identity);
        var original = start.ClientPlaybackContext.Deliveries["original_http"].Subtitles;
        Assert.False(original.EmbeddedBitmap);
        PlaybackProbe.AssertSame(ConsoleEvidence.Default.Subtitles.NativeEmbedded, original.NativeEmbedded);
        foreach (var delivery in new[] { "progressive", "hls" })
        {
            var caps = start.ClientPlaybackContext.Deliveries[delivery].Subtitles;
            Assert.True(caps.EmbeddedBitmap); // Server only serves embedded PGS (.sup) under this claim.
            Assert.False(caps.SidecarBitmap); // No external bitmaps, VobSub .idx/.sub, or DVB sidecars.
            Assert.Empty(caps.NativeEmbedded);
            Assert.True(caps.SidecarText && caps.AssStyling && caps.FontAttachments);
        }
        var withdrawn = PlaybackStartBuilder.Build("file", "profile", "attempt", 0, PlaybackSelection.Auto,
            device with { Subtitles = device.Subtitles with { EmbeddedBitmap = false } }, Identity);
        Assert.All(withdrawn.ClientPlaybackContext.Deliveries.Values, d => Assert.False(d.Subtitles.EmbeddedBitmap));
    }

    [Fact]
    public void OriginalSubRipNeedsATextSidecarClaim()
    {
        var start = PlaybackStartBuilder.Build("file", "profile", "attempt-id", 0, PlaybackSelection.Auto,
            ConsoleEvidence.Default with { Subtitles = new() }, Identity);
        Assert.Equal(start.ClientFeatures, PlaybackStartBuilder.Sent(start, ["subrip_sidecar_v1"]).ClientFeatures);
        Assert.Equal(start.ClientFeatures, PlaybackStartBuilder.Sent(start, null).ClientFeatures);
    }

    [Theory]
    [InlineData(null)]
    [InlineData(-1)]
    public async Task AutoAndDetailOffOmitTheServerTrackPair(int? subtitle)
    {
        // TvPlaybackSelectorRow.kt keeps Off=-1 locally; PlaybackSessionManager.kt must omit it on v3.
        var selection = new PlaybackSelection(SubtitleIndex: subtitle);
        var stub = new StubHandler().Enqueue(Capabilities).Enqueue(HttpStatusCode.Created, Decision);
        using var server = new HandlerServer(stub);
        using var client = Create(server);
        await client.Playback.StartAsync(Start(selection), new Installation());
        using var json = JsonDocument.Parse(stub.RequestBodies[1]!);
        var body = json.RootElement;
        Assert.False(body.TryGetProperty("audio_track_id", out _));
        Assert.False(body.TryGetProperty("audio_track_index", out _));
        Assert.False(body.TryGetProperty("subtitle_track_id", out _));
        Assert.False(body.TryGetProperty("subtitle_track_index", out _));
        Assert.Equal(subtitle, selection.SubtitleIndex);
        Assert.Equal(0, body.GetProperty("start_position").GetDouble());
    }

    [Fact]
    public async Task ExplicitVersionAndTrackOrdinalsAreNotRenumbered()
    {
        var stub = new StubHandler().Enqueue(Capabilities).Enqueue(HttpStatusCode.Created, Decision);
        using var server = new HandlerServer(stub);
        using var client = Create(server);
        await client.Playback.StartAsync(Start(new("picked-file", 0, 7), position: null), new Installation());
        using var json = JsonDocument.Parse(stub.RequestBodies[1]!);
        var body = json.RootElement;
        Assert.Equal("picked-file", body.GetProperty("file_id").GetString());
        Assert.Equal(0, body.GetProperty("audio_track_index").GetInt32());
        Assert.Equal("file:picked-file:audio:0", body.GetProperty("audio_track_id").GetString());
        Assert.Equal(7, body.GetProperty("subtitle_track_index").GetInt32());
        Assert.Equal("file:picked-file:subtitle:7", body.GetProperty("subtitle_track_id").GetString());
        Assert.False(body.TryGetProperty("start_position", out _));
    }

    [Fact]
    public void DetailAutoUsesTheExistingVersionResolver()
    {
        var detail = TitleTestSupport.Title(new()
        {
            ContentId = "item", Type = "movie", Title = "Movie", UserData = new() { LastFileId = "last" },
            Versions = [new FileVersion { FileId = "best", Resolution = "2160p" }, new FileVersion { FileId = "last", Resolution = "1080p" }],
        });
        // History names only the edition; Auto starts the file the page shows (DetailVersionSelector.kt).
        var start = PlaybackStartBuilder.Build(detail, PlaybackSelection.Auto, "profile", "attempt-id", null, ConsoleEvidence.Default, Identity);
        Assert.Equal("best", start.FileId);
        Assert.Equal("last", PlaybackStartBuilder.Build(detail, new("last"), "profile", "attempt-id", 0, ConsoleEvidence.Default, Identity).FileId);
        Assert.Equal("best", PlaybackStartBuilder.Build(detail, new("best"), "profile", "attempt-id", 0, ConsoleEvidence.Default, Identity).FileId);
        Assert.Throws<ArgumentException>(() => PlaybackStartBuilder.Build(detail, new("gone"), "profile", "attempt-id", 0, ConsoleEvidence.Default, Identity));
    }

    [Fact]
    public void DeviceVideoDecodeDefaultsToEmpty()
    {
        var device = new DeviceCapabilities([], [], [], [], 2, new(), new());
        var start = PlaybackStartBuilder.Build("file", "profile", "attempt-id", null, PlaybackSelection.Auto, device, Identity);

        Assert.Empty(device.VideoDecode);
        Assert.Empty(start.ClientCapabilities.VideoDecode);
    }

    [Fact]
    public void BuilderCopiesDeviceVideoDecodeEntries()
    {
        var device = ConsoleEvidence.Default with
        {
            VideoDecode = [new("h264", "test decoder", ["high"], [40], [8], 1280, 720, 30, 5000, true)],
        };
        var start = PlaybackStartBuilder.Build("file", "profile", "attempt-id", null, PlaybackSelection.Auto, device, Identity);

        PlaybackProbe.AssertSame(device.VideoDecode, start.ClientCapabilities.VideoDecode);
    }

    [Fact]
    public async Task ConsoleClaimsOnlyTheMeasuredBaselineInEveryDelivery()
    {
        var stub = new StubHandler().Enqueue(Capabilities).Enqueue(HttpStatusCode.Created, Decision);
        using var server = new HandlerServer(stub);
        using var client = Create(server);
        await client.Playback.StartAsync(Start(), new Installation());
        using var json = JsonDocument.Parse(stub.RequestBodies[1]!);
        var caps = json.RootElement.GetProperty("client_capabilities");
        Assert.Equal(ConsoleEvidence.Default.Containers, Strings(caps.GetProperty("containers")));
        Assert.Equal(SoftwareDecodePolicy.FfmpegVideoCodecs, Strings(caps.GetProperty("codecs_video")));
        Assert.Equal(SoftwareDecodePolicy.SystemAudioCodecs.Concat(SoftwareDecodePolicy.AudioCodecs), Strings(caps.GetProperty("codecs_audio")));
        Assert.Contains("pcm_s24le", Strings(caps.GetProperty("codecs_audio")));
        Assert.Contains("mp2", Strings(caps.GetProperty("codecs_audio")));
        Assert.False(caps.GetProperty("hdr").GetBoolean());
        Assert.Empty(caps.GetProperty("audio_passthrough").GetProperty("passthrough_codecs").EnumerateArray());
        Assert.Equal("platform_attested", caps.GetProperty("video_evidence").GetString());
        Assert.Empty(caps.GetProperty("codecs_video_hardware").EnumerateArray());
        var videoDecode = caps.GetProperty("video_decode").EnumerateArray().ToArray();
        Assert.Equal(new[] { "h264", "hevc", "av1" }, videoDecode.Take(3).Select(entry => entry.GetProperty("codec").GetString()));
        Assert.Equal(new[] { 8 }, videoDecode[0].GetProperty("bit_depths").EnumerateArray().Select(value => value.GetInt32()));
        Assert.Equal(new[] { 8, 10 }, videoDecode[1].GetProperty("bit_depths").EnumerateArray().Select(value => value.GetInt32()));
        Assert.All(videoDecode.Take(2), entry =>
        {
            Assert.Equal("Media Foundation", entry.GetProperty("decoder_name").GetString());
            Assert.Empty(entry.GetProperty("profiles").EnumerateArray());
            Assert.Empty(entry.GetProperty("levels").EnumerateArray());
            Assert.Equal(1920, entry.GetProperty("max_width").GetInt32());
            Assert.Equal(1080, entry.GetProperty("max_height").GetInt32());
            Assert.Equal(60, entry.GetProperty("max_frame_rate").GetDouble());
            Assert.True(!entry.TryGetProperty("max_bitrate_kbps", out var bitrate) || bitrate.ValueKind == JsonValueKind.Null);
            Assert.True(entry.GetProperty("hardware").GetBoolean());
        });
        var av1 = videoDecode[2];
        Assert.Equal("dav1d", av1.GetProperty("decoder_name").GetString());
        Assert.False(av1.GetProperty("hardware").GetBoolean());
        Assert.Equal(new[] { "main" }, av1.GetProperty("profiles").EnumerateArray().Select(value => value.GetString()));
        Assert.Equal(new[] { 8, 10 }, av1.GetProperty("bit_depths").EnumerateArray().Select(value => value.GetInt32()));
        Assert.Equal(1920, av1.GetProperty("max_width").GetInt32());
        Assert.Equal(1080, av1.GetProperty("max_height").GetInt32());
        Assert.Equal(60, av1.GetProperty("max_frame_rate").GetDouble());
        Assert.False(av1.TryGetProperty("max_bitrate_kbps", out _));
        var context = json.RootElement.GetProperty("client_playback_context");
        Assert.Equal("tv", context.GetProperty("form_factor").GetString());
        Assert.Equal("0.1.0", context.GetProperty("app_version").GetString());
        Assert.Equal("xbox", context.GetProperty("device").GetProperty("platform").GetString());
        Assert.False(context.TryGetProperty("platform", out _));
        Assert.False(context.TryGetProperty("features", out _));
        Assert.Equal("unknown", context.GetProperty("output").GetProperty("display").GetProperty("hdr_evidence").GetString());
        var deliveries = context.GetProperty("deliveries");
        Assert.Equal(new[] { "original_http", "progressive", "hls" }, deliveries.EnumerateObject().Select(property => property.Name));
        foreach (var property in deliveries.EnumerateObject())
        {
            var delivery = property.Value;
            // The original declares everything FFmpeg decodes (owner, 2026-11-17); FFmpeg reads both packages but they
            // carry only the codecs verified there, AV1 kept off HLS (owner, 2026-11-16).
            Assert.Equal(property.Name switch
                {
                    "original_http" => SoftwareDecodePolicy.FfmpegVideoCodecs.ToArray(),
                    "hls" => SoftwareDecodePolicy.FfmpegVideoCodecs.Where(codec => codec != "av1"
                        && SoftwareDecodePolicy.PackagedVideoCodecs.Contains(codec)).ToArray(),
                    _ => SoftwareDecodePolicy.FfmpegVideoCodecs.Where(SoftwareDecodePolicy.PackagedVideoCodecs.Contains).ToArray(),
                },
                Strings(delivery.GetProperty("video_codecs")));
            Assert.Equal(property.Name switch
                {
                    "hls" => SoftwareDecodePolicy.SystemAudioCodecs,
                    // Only MP4-muxable audio is copied into the progressive remux; the rest converts.
                    "progressive" => ConsoleEvidence.Default.AudioDecodeCodecs.Where(new[] { "aac", "ac3", "eac3", "mp3", "flac", "opus", "alac" }.Contains).ToArray(),
                    _ => ConsoleEvidence.Default.AudioDecodeCodecs,
                },
                Strings(delivery.GetProperty("audio_decode_codecs")));
            Assert.Empty(delivery.GetProperty("audio_passthrough_codecs").EnumerateArray());
            Assert.Equal(8, delivery.GetProperty("max_channels").GetInt32());
            var hdr = delivery.GetProperty("hdr_details");
            Assert.False(hdr.GetProperty("hdr10").GetBoolean());
            Assert.False(hdr.GetProperty("hdr10_plus").GetBoolean());
            Assert.False(hdr.GetProperty("hlg").GetBoolean());
            Assert.Empty(hdr.GetProperty("dolby_vision_profiles").EnumerateArray());
            Assert.Equal(property.Name == "original_http" ? new[] { "client_dv7_to_hdr10" } : [],
                delivery.GetProperty("transformations").EnumerateArray().Select(recipe => recipe.GetProperty("name").GetString()));
            Assert.Equal(property.Name == "original_http"
                    ? new[] { PlaybackProtocol.ClientSelectedAudioTrackClaim, PlaybackProtocol.ClientDolbyVision8BaseLayerClaim } : [],
                Strings(delivery.GetProperty("validated_claims")));
            // The overlay draws text sidecars, native MKV bitmaps, and PGS sidecars on packaged routes.
            var subtitles = delivery.GetProperty("subtitles");
            Assert.True(subtitles.GetProperty("sidecar_text").GetBoolean());
            Assert.True(subtitles.GetProperty("ass_styling").GetBoolean());
            Assert.True(subtitles.GetProperty("font_attachments").GetBoolean());
            Assert.False(subtitles.GetProperty("embedded_text").GetBoolean());
            Assert.Equal(property.Name != "original_http", subtitles.GetProperty("embedded_bitmap").GetBoolean());
            Assert.False(subtitles.GetProperty("sidecar_bitmap").GetBoolean());
            var embedded = subtitles.GetProperty("native_embedded");
            if (property.Name != "original_http")
            {
                Assert.Empty(embedded.EnumerateArray());
                continue;
            }
            var entry = Assert.Single(embedded.EnumerateArray());
            Assert.Equal("mkv", entry.GetProperty("container").GetString());
            Assert.Equal(new[] { "hdmv_pgs_subtitle", "dvd_subtitle", "dvb_subtitle" }, Strings(entry.GetProperty("codecs")));
            Assert.Equal("ffmpeg_stream_index", entry.GetProperty("track_identity").GetString());
            Assert.False(entry.GetProperty("ass_styling").GetBoolean());
            Assert.False(entry.GetProperty("font_attachments").GetBoolean());
        }
        var progressive = deliveries.GetProperty("progressive");
        Assert.True(progressive.GetProperty("enabled").GetBoolean());
        Assert.True(progressive.GetProperty("supported_on_device").GetBoolean());
        Assert.Equal(new[] { "mp4" }, Strings(progressive.GetProperty("containers")));
        Assert.Equal(new[] { "progressive_range_refusal_v1" }, Strings(progressive.GetProperty("features")));
        Assert.Empty(Strings(deliveries.GetProperty("original_http").GetProperty("features")));
        Assert.Empty(Strings(deliveries.GetProperty("hls").GetProperty("features")));
        Assert.Equal(new[] { "m3u8", "hls" }, Strings(deliveries.GetProperty("hls").GetProperty("containers")));
    }

    [Fact]
    public async Task ReplanUsesTheSameTypedContextAndInjectsInstallationId()
    {
        var stub = new StubHandler().Enqueue(Decision);
        using var server = new HandlerServer(stub);
        using var client = Create(server);
        var start = Start();
        var request = new PlaybackReplanRequestV3("attempt-id", "replan-id", "failed-plan", "plan-attempt", "opaque-key",
            ["opaque-key"], 1, 45.25, new(new("file:file:audio:0", 0)), start.ClientFeatures,
            start.ClientCapabilities, start.ClientPlaybackContext)
        {
            Failure = new("decoder_failed", DecoderName: "platform"),
        };
        await client.Playback.ReplanAsync("session", request, new Installation());
        Assert.Equal("/api/v2/playback/session/replan", stub.Requests[0].RequestUri!.AbsolutePath);
        using var json = JsonDocument.Parse(stub.RequestBodies[0]!);
        var body = json.RootElement;
        Assert.Equal("installation", body.GetProperty("installation_id").GetString());
        Assert.Equal("replan-id", body.GetProperty("replan_request_id").GetString());
        Assert.Equal("opaque-key", body.GetProperty("plan_attempt_key").GetString());
        Assert.Equal(45.25, body.GetProperty("position_seconds").GetDouble());
        Assert.Equal(0, body.GetProperty("selected_tracks").GetProperty("audio").GetProperty("index").GetInt32());
        Assert.Equal("decoder_failed", body.GetProperty("failure").GetProperty("classification").GetString());
        Assert.Equal("platform", body.GetProperty("failure").GetProperty("decoder_name").GetString());
        Assert.True(body.GetProperty("client_playback_context").GetProperty("deliveries").TryGetProperty("original_http", out _));
    }

    [Fact]
    public async Task AdmissionRejectsUnsupportedOrWrongInstallationBeforeStarting()
    {
        var stub = new StubHandler().Enqueue(Capabilities);
        using var server = new HandlerServer(stub);
        using var client = Create(server);
        await Assert.ThrowsAsync<InvalidOperationException>(() => client.Playback.StartAsync(Start(), new Installation("other")));
        Assert.Single(stub.Requests);
        stub.Enqueue(Capabilities.Replace("sequenced_progress_v1", "other_feature"));
        await Assert.ThrowsAsync<InvalidOperationException>(() => client.Playback.StartAsync(Start(), new Installation()));
        Assert.Equal(2, stub.Requests.Count);
    }

    [Fact]
    public async Task StartIsSingleAttemptIncludingAuthRejection()
    {
        using var server = LoopbackApiServer.InOrder(Capabilities, new(401, """{"title":"Unauthorized","status":401}"""));
        using var client = Create(server);
        await Assert.ThrowsAnyAsync<ApiException>(() => client.Playback.StartAsync(Start(), new Installation()));
        Assert.Equal(2, server.Requests.Length);
        Assert.DoesNotContain(server.Requests, request => request.Path.Contains("refresh"));
    }

    [Theory]
    [InlineData(-1)]
    [InlineData(double.NaN)]
    [InlineData(double.PositiveInfinity)]
    public void InvalidPositionsAreRejectedLocally(double position) =>
        Assert.Throws<ArgumentOutOfRangeException>(() => Start(position: position));

    private static IEnumerable<string?> Strings(JsonElement array) => array.EnumerateArray().Select(element => element.GetString());
}
