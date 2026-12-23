using System.Net;
using static Bale.Core.Tests.PlaybackTestSupport;

namespace Bale.Core.Tests;

/// <summary>bale-cli's play-plan --inspect-hls: the only one that reads a plan's playlists in C#.</summary>
public sealed class PlayPlanHlsTests
{
    private const string Master = "/api/v2/stream/session/master.m3u8";

    private static Task<string> DescribeAsync(SiloClient client, string url = Master)
    {
        var plan = PlaybackMediaTestSupport.Plan(url);
        plan.Stream!.Headers = new() { ["X-Plan-Header"] = "plan" };
        return PlayPlanHls.DescribeAsync(client.Playback.OpenMedia(plan), client.Server, CancellationToken.None);
    }

    [Fact]
    public async Task TheFirstVariantIsDescribedWithoutItsAddresses()
    {
        using var server = LoopbackApiServer.InOrder(
            "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1\nvideo/main.m3u8?sequence=2&grant=opaque\n#EXT-X-STREAM-INF:BANDWIDTH=2\nother.m3u8\n",
            "#EXTM3U\r\n#EXT-X-PLAYLIST-TYPE:EVENT\r\n#EXT-X-MAP:URI=\"init.mp4?grant=opaque\"\r\n#EXTINF:4.5,\r\n0.m4s?grant=opaque\r\n#EXTINF:NaN,\r\n1.m4s\r\n");
        using var client = Create(server);
        Assert.Equal("hls type=EVENT endlist=False start_tag=False init_map=True segments=2 produced_seconds=4.5", await DescribeAsync(client));
        Assert.Equal([Master, "/api/v2/stream/session/video/main.m3u8?sequence=2&grant=opaque"], server.Requests.Select(request => request.Target));
        Assert.All(server.Requests, request =>
        {
            Assert.Equal("GET", request.Method);
            Assert.Equal("Bearer test-access", request.Headers["Authorization"]);
            Assert.Equal("profile", request.Headers["X-Profile-Id"]);
            Assert.Equal("test-profile-proof", request.Headers["X-Profile-Token"]);
            Assert.Equal("plan", request.Headers["X-Plan-Header"]);
        });
    }

    [Theory]
    [InlineData("https://elsewhere.example.com/api/v2/stream/session/main.m3u8")]
    [InlineData("/api/v2/account/me")]
    public async Task AVariantOutsideTheMediaRoutesIsNotAskedFor(string variant)
    {
        using var server = LoopbackApiServer.InOrder($"#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1\n{variant}\n");
        using var client = Create(server);
        var error = await Assert.ThrowsAsync<InvalidDataException>(() => DescribeAsync(client));
        Assert.DoesNotContain(variant, error.Message);
        Assert.Single(server.Requests);
    }

    [Fact]
    public async Task ARefusedPlaylistAndARedirectGiveTheirStatusOnly()
    {
        using var server = LoopbackApiServer.InOrder(new(403, "https://silo.example.com/sensitive"),
            new(302) { Headers = [("Location", "https://silo.example.com/sensitive")] });
        using var client = Create(server);
        foreach (var status in new[] { HttpStatusCode.Forbidden, HttpStatusCode.Found })
        {
            var error = await Assert.ThrowsAsync<HttpRequestException>(() => DescribeAsync(client));
            Assert.Equal(status, error.StatusCode);
            Assert.Equal("The media request failed.", error.Message);
        }
        Assert.Equal(2, server.Requests.Length);
    }

    [Fact]
    public async Task APlanThatIsNotHlsIsRefused()
    {
        using var server = LoopbackApiServer.InOrder();
        using var client = Create(server);
        await Assert.ThrowsAsync<InvalidOperationException>(() => DescribeAsync(client, "/api/v2/stream/session/file.mp4"));
        Assert.Empty(server.Requests);
    }
}
