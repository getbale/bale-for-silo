using System.Net;
using Bale.Core.Playback;
using TokenPair = Bale.Core.Auth.TokenPair;
using static Bale.Core.Tests.PlaybackMediaTestSupport;
using static Bale.Core.Tests.PlaybackTestSupport;

namespace Bale.Core.Tests;

public class PlaybackMediaTests
{
    private static SiloClient Create(HttpMessageHandler transport) => CreateAt(new("https://silo.example.com"), transport);

    [Fact]
    public void OpenMediaCapturesSourceMetadataAndTheTwoClocks()
    {
        using var client = Create(new StubHandler());
        var media = client.Playback.OpenMedia(Plan());
        Assert.Equal(new Uri("https://silo.example.com/api/v2/stream/session/file.mp4"), media.Uri);
        Assert.Equal("video/mp4", media.MimeType);
        Assert.Equal("mp4", media.Container);
        Assert.Equal("original_http", media.Delivery);
        Assert.False(media.IsHls);
        Assert.Equal(1800, media.DurationSeconds);
        Assert.Equal(new PlaybackTimeline(120, 0, 120), media.Timeline);
    }

    [Fact]
    public void MissingSourceDurationRemainsUnknown()
    {
        using var client = Create(new StubHandler());
        var plan = Plan();
        plan.Source = null;
        plan.Timeline = null;
        var media = client.Playback.OpenMedia(plan);
        Assert.Null(media.DurationSeconds);
        Assert.Equal(new PlaybackTimeline(0, 0, 0), media.Timeline);
    }

    [Theory]
    [InlineData("HLS", "original_http", "/api/v2/stream/session/master", true)]
    [InlineData("http", "transcoded_HLS", "/api/v2/stream/session/master", true)]
    [InlineData("http", "original_http", "/api/v2/stream/session/master.M3U8?seek=0", true)]
    [InlineData(null, null, "/api/v2/stream/session/master", false)]
    public void HlsDetectionUsesProtocolDeliveryOrPath(string? protocol, string? delivery, string url, bool expected)
    {
        using var client = Create(new StubHandler());
        var plan = Plan(url);
        plan.Stream!.Protocol = protocol;
        plan.Delivery = delivery;
        Assert.Equal(expected, client.Playback.OpenMedia(plan).IsHls);
    }

    [Theory]
    [InlineData(null)]
    [InlineData("")]
    [InlineData("https://silo.example.com/api/v2/stream/session/file.mp4")]
    [InlineData("https://elsewhere.example.com/api/v2/stream/session/file.mp4")]
    public void OpenMediaRejectsAnUnplayableOrAbsoluteUrlWithoutEchoingIt(string? url)
    {
        using var client = Create(new StubHandler());
        var error = Assert.Throws<InvalidDataException>(() => client.Playback.OpenMedia(Plan(url)));
        Assert.Equal("The playback plan has no playable stream.", error.Message);
    }

    [Fact]
    public void OpenMediaRequiresASignedInProfile()
    {
        using var client = new SiloClient(new Uri("https://silo.example.com"), Identity, new StubHandler());
        Assert.Throws<InvalidOperationException>(() => client.Playback.OpenMedia(Plan()));
    }

    /// <summary>
    /// The plan's own headers go with every request for the film as they were when it was opened, but never a bearer. A
    /// plan that named a profile would come after the viewer's own, and the server reads a header's first value.
    /// </summary>
    [Fact]
    public async Task MediaRequestsUseACopyOfThePlansHeadersAfterTheViewersOwn()
    {
        using var server = new LoopbackMediaServer(Data);
        using var client = RustRangeStreamTests.Client(server);
        var plan = Plan();
        plan.Stream!.Headers = new()
        {
            ["aUtHoRiZaTiOn"] = "untrusted-plan-bearer",
            ["X-Profile-Id"] = "untrusted-profile",
            ["X-Profile-Token"] = "untrusted-proof",
            ["X-Plan-Header"] = "original",
        };
        var media = client.Playback.OpenMedia(plan);
        plan.Stream.Headers["X-Plan-Header"] = "mutated";
        await using (var stream = await media.OpenNativeStreamAsync(default)) await stream.ReadExactlyAsync(new byte[1]);
        // The open, and the block that was read.
        Assert.True(server.Requests.Count >= 2);
        Assert.All(server.Requests, request =>
        {
            string[] Values(string name) => request.Headers.Where(header => header.Key == name).Select(header => header.Value).ToArray();
            Assert.Equal(["original"], Values("x-plan-header"));
            Assert.Equal(["Bearer test-access"], Values("authorization"));
            Assert.Equal("profile", Values("x-profile-id")[0]);
            Assert.Equal("test-profile-proof", Values("x-profile-token")[0]);
            Assert.Equal(["device"], Values("x-silo-device-id"));
        });
    }

    [Theory]
    [InlineData("https://elsewhere.example.com/api/v2/stream/session/subtitles/3.ass")]
    [InlineData("/api/v2/account/me")]
    public async Task AddressesOutsideTheMediaRoutesFailBeforeSending(string address)
    {
        using var server = new LoopbackApiServer(_ => (200, ""));
        using var client = PlaybackTestSupport.Create(server);
        var media = client.Playback.OpenMedia(Plan());
        var outside = new Uri(server.Uri, address);
        Func<Task>[] fetches =
        [
            () => media.StageSubtitleAsync(Script(outside), default),
            () => media.StageSubtitleAsync(Script(SubtitleOn(server), outside), default),
            () => media.StagePgsSubtitlesAsync(Images(outside), PgsSubtitleRange.At(0), default),
        ];
        foreach (var fetch in fetches)
        {
            var error = await Assert.ThrowsAsync<InvalidOperationException>(fetch);
            Assert.DoesNotContain(address, error.Message);
        }
        Assert.Empty(server.Requests);
    }

    [Theory]
    [InlineData("other-profile")]
    [InlineData("profile")]
    public async Task CapturedMediaCannotAdoptALaterProfileSelection(string nextProfile)
    {
        using var server = new LoopbackApiServer(_ => (200, ""));
        using var client = PlaybackTestSupport.Create(server);
        var media = client.Playback.OpenMedia(Plan());
        client.UseProfile(nextProfile);
        await AssertNothingIsFetchedAsync(server, media);
    }

    [Fact]
    public async Task CapturedMediaCannotAdoptAnotherLogin()
    {
        using var server = new LoopbackApiServer(_ => (200, ""));
        using var client = PlaybackTestSupport.Create(server);
        var media = client.Playback.OpenMedia(Plan());
        client.SignIn(new TokenPair { AccessToken = "other-test-access", ExpiresIn = 3600 }, "profile");
        await AssertNothingIsFetchedAsync(server, media);
    }

    /// <summary>The film and both kinds of subtitles belong to the viewer who opened them.</summary>
    private static async Task AssertNothingIsFetchedAsync(LoopbackApiServer server, PlaybackMedia media)
    {
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => media.OpenNativeStreamAsync(default));
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => media.StageSubtitleAsync(Script(SubtitleOn(server)), default));
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() =>
            media.StagePgsSubtitlesAsync(Images(SubtitleOn(server)), PgsSubtitleRange.At(0), default));
        Assert.Empty(server.Requests);
    }

    [Fact]
    public async Task AFailedFetchGivesTheStatusButNothingTheServerSaid()
    {
        using var server = new LoopbackApiServer(_ => (403, "https://silo.example.com/sensitive"));
        using var client = PlaybackTestSupport.Create(server);
        var media = client.Playback.OpenMedia(Plan());
        Func<Task>[] fetches =
        [
            () => media.StageSubtitleAsync(Script(SubtitleOn(server)), default),
            () => media.StagePgsSubtitlesAsync(Images(SubtitleOn(server)), PgsSubtitleRange.At(0), default),
        ];
        foreach (var fetch in fetches)
        {
            var error = await Assert.ThrowsAsync<HttpRequestException>(fetch);
            Assert.Equal(HttpStatusCode.Forbidden, error.StatusCode);
            Assert.Equal("The media request failed.", error.Message);
        }
        Assert.Equal(fetches.Length, server.Requests.Length);
    }

    [Fact]
    public async Task A401RenewsTheLoginOnceAndKeepsTheViewer()
    {
        using var server = LoopbackApiServer.InOrder(new(401, """{"status":401}"""),
            """{"access_token":"rotated-test-access","refresh_token":"rotated-test-refresh","expires_in":3600}""", "media bytes");
        using var client = PlaybackTestSupport.Create(server);
        var media = client.Playback.OpenMedia(Plan());
        using var script = await media.StageSubtitleAsync(Script(SubtitleOn(server)), default);
        Assert.Equal("media bytes".Length, script.TextLength);
        Assert.Equal(["GET", "POST", "GET"], server.Requests.Select(request => request.Method));
        Assert.EndsWith("/api/v2/auth/refresh", server.Requests[1].Path);
        Assert.Equal("Bearer rotated-test-access", server.Requests[2].Headers["Authorization"]);
        Assert.Equal("profile", server.Requests[2].Headers["X-Profile-Id"]);
        Assert.Equal("test-profile-proof", server.Requests[2].Headers["X-Profile-Token"]);
    }

    private static Uri SubtitleOn(LoopbackApiServer server) => new(server.Uri, "/api/v2/stream/session/subtitles/3.ass?file_id=42");

    private static PlaybackSubtitleSource Script(Uri uri, Uri? fonts = null) => new(uri, PlaybackSubtitleSource.Ass, "render", 0, fonts);

    private static PlaybackSubtitleSource Images(Uri uri) => new(uri, PlaybackSubtitleSource.Pgs, "render", 0, null);
}
