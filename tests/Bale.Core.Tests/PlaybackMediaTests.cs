using Bale.Core.Playback;
using TokenPair = Bale.Core.Auth.TokenPair;
using static Bale.Core.Tests.PlaybackMediaTestSupport;
using static Bale.Core.Tests.PlaybackTestSupport;

namespace Bale.Core.Tests;

public class PlaybackMediaTests
{
    private static SiloClient Create() => CreateAt(new("https://silo.example.com"));

    [Fact]
    public void OpenMediaCapturesSourceMetadataAndTheTwoClocks()
    {
        using var client = Create();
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
        using var client = Create();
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
        using var client = Create();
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
        using var client = Create();
        var error = Assert.Throws<InvalidDataException>(() => client.Playback.OpenMedia(Plan(url)));
        Assert.Equal("The playback plan has no playable stream.", error.Message);
    }

    [Fact]
    public void OpenMediaRequiresASignedInProfile()
    {
        using var client = new SiloClient(new Uri("https://silo.example.com"), Identity);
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
        // The open brings the first block along.
        Assert.NotEmpty(server.Requests);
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

    /// <summary>The film belongs to the viewer who opened it.</summary>
    private static async Task AssertNothingIsFetchedAsync(LoopbackApiServer server, PlaybackMedia media)
    {
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => media.OpenNativeStreamAsync(default));
        Assert.Empty(server.Requests);
    }
}
