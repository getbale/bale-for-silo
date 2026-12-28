using System.Net;
using Bale.Core.Connection;
using Bale.Core.Playback;
using static Bale.Core.Tests.RustRangeStreamTestSupport;
using static Bale.Core.Tests.RustRangeStreamTests;

namespace Bale.Core.Tests;

/// <summary>
/// The player's film reader (native/bale-core/src/film_reader.rs) with the engine's reader behind it, over a real loopback
/// HTTP server: the same promises to the player as Bale's older one (<see cref="RustRangeStreamTests"/>). How it fetches is
/// the engine's own business and tested there.
/// </summary>
public sealed class FilmReaderTests
{
    private static readonly byte[] Film = LargePayload;

    private static Task<RustRangeStream> OpenFilmAsync(SiloClient client, double startSeconds = 0) =>
        client.Playback.OpenMedia(PlaybackMediaTestSupport.Plan()).OpenNativeStreamAsync(default, startSeconds: startSeconds);

    private static async Task<byte[]> ReadAtAsync(RustRangeStream stream, long position, int count = 100)
    {
        stream.Position = position;
        var bytes = new byte[count];
        await Task.Run(() => stream.ReadExactly(bytes)).WaitAsync(WaitLimit);
        return bytes;
    }

    [Theory]
    [InlineData(0)]
    [InlineData(1)]
    [InlineData(2)]
    public async Task RandomReadsMatchTheFilm(int seed)
    {
        using var server = new LoopbackMediaServer(Film);
        using var client = Client(server);
        await using var stream = await OpenFilmAsync(client);
        Assert.True(stream.SupportsRanges);
        Assert.Null(stream.PrefetchBlocks);
        Assert.Equal(Film.Length, stream.Length);
        ReadRandomly(stream, seed, Film);
        Assert.False(stream.LastReadFailed);
        Assert.True(stream.BytesRead > 0 && stream.DownloadedBytes > 0);
        Assert.Equal(0, stream.Http3Bytes);
    }

    [Fact]
    public async Task AServerWithoutRangesIsReadFromOneBody()
    {
        using var server = new LoopbackMediaServer(Film[..(2 * BlockSize)]) { IgnoreRanges = true };
        using var client = Client(server);
        await using var stream = await OpenFilmAsync(client);
        Assert.False(stream.SupportsRanges);
        ReadRandomly(stream, 7, Film[..(2 * BlockSize)]);
    }

    [Fact]
    public async Task EveryRequestSendsTheClientsIdentityAndCredentialHeaders()
    {
        using var server = new LoopbackMediaServer(Film);
        using var client = Client(server);
        await using (var stream = await OpenFilmAsync(client)) await ReadAtAsync(stream, 30 * BlockSize);
        Assert.True(server.Requests.Count >= 2);
        Assert.All(server.Requests, request =>
        {
            string Value(string name) => request.Headers.Single(header => header.Key == name).Value;
            Assert.Equal("Bearer test-access", Value("authorization"));
            Assert.Equal("profile", Value("x-profile-id"));
            Assert.Equal("test-profile-proof", Value("x-profile-token"));
            Assert.Equal(PlaybackTestSupport.Identity.DeviceId, Value("x-silo-device-id"));
            Assert.Equal(PlaybackTestSupport.Identity.ClientName, Value("x-silo-client"));
            Assert.Equal(Reference.SiloRequestHandler.UserAgent(PlaybackTestSupport.Identity), Value("user-agent"));
        });
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task DisposingOrStoppingWakesAStalledRead(bool dispose)
    {
        using var server = new LoopbackMediaServer(Film) { StallBlockRequests = true };
        using var client = Client(server);
        await using var stream = await OpenFilmAsync(client);
        var read = ReadAtAsync(stream, 30 * BlockSize);
        await Task.Delay(300);
        Assert.False(read.IsCompleted);
        if (dispose) stream.Dispose();
        else stream.StopReading();
        await Assert.ThrowsAsync<ObjectDisposedException>(() => read.WaitAsync(TimeSpan.FromSeconds(5)));
        await Assert.ThrowsAsync<ObjectDisposedException>(() => ReadAtAsync(stream, 0).WaitAsync(TimeSpan.FromSeconds(5)));
    }

    [Fact]
    public async Task A401MidFilmRefreshesOnceAndGoesOn()
    {
        using var server = new LoopbackMediaServer(Film);
        using var client = Client(server);
        await using var stream = await OpenFilmAsync(client);
        await ReadAtAsync(stream, 0);
        // The server revokes the bearer; the refresh endpoint hands out its replacement.
        server.AcceptedBearer = server.RefreshedBearer = "rotated-access";
        Assert.Equal(Film[(45 * BlockSize)..(45 * BlockSize + 100)], await ReadAtAsync(stream, 45 * BlockSize));
        Assert.Equal(1, server.Refreshes);
        Assert.Equal("rotated-access", client.AccessToken);
        Assert.True(server.Rejections >= 1);
    }

    [Fact]
    public async Task A401AfterTheRefreshFailsTheRead()
    {
        using var server = new LoopbackMediaServer(Film);
        using var client = Client(server);
        await using var stream = await OpenFilmAsync(client);
        server.AcceptedBearer = "nothing-the-refresh-returns";
        server.RefreshedBearer = "rotated-access";
        var error = await Assert.ThrowsAsync<HttpRequestException>(() => ReadAtAsync(stream, 45 * BlockSize));
        Assert.Equal(HttpStatusCode.Unauthorized, error.StatusCode);
        Assert.True(server.Refreshes >= 1);
        Assert.True(stream.LastReadFailed);
    }

    [Fact]
    public async Task A401AtOpenRefreshesAndRetries()
    {
        using var server = new LoopbackMediaServer(Film) { AcceptedBearer = "rotated-access", RefreshedBearer = "rotated-access" };
        using var client = Client(server);
        await using var stream = await OpenFilmAsync(client);
        Assert.Equal(Film.Length, stream.Length);
        Assert.Equal(Film[..100], await ReadAtAsync(stream, 0));
        Assert.Equal(1, server.Refreshes);
    }

    [Fact]
    public async Task TheHeaderCheckHandsOverATokenRefreshedAheadOfExpiry()
    {
        using var server = new LoopbackMediaServer(Film) { RefreshedBearer = "first-refresh", RefreshExpiresIn = 60 };
        // Inside the session's two-minute refresh margin: opening refreshes once.
        using var client = Client(server, expiresIn: 60);
        await using var stream = await OpenFilmAsync(client);
        await ReadAtAsync(stream, 0);
        Assert.Equal(1, server.Refreshes);
        server.RefreshedBearer = "second-refresh";
        await stream.CheckHeadersAsync(default);
        Assert.Equal(2, server.Refreshes);
        var before = server.Requests.Count;
        await ReadAtAsync(stream, 45 * BlockSize);
        Assert.Contains(server.Requests.Skip(before), request =>
            request.Headers.Contains(new("authorization", "Bearer second-refresh")));
    }

    /// <summary>Another profile's identity never reaches an open film, neither by a header check nor by a 401.</summary>
    [Fact]
    public async Task AProfileChangeNeverReachesAnOpenFilmsRequests()
    {
        using var server = new LoopbackMediaServer(Film);
        using var client = Client(server);
        await using var stream = await OpenFilmAsync(client);
        client.UseProfile("other-profile");
        await stream.CheckHeadersAsync(default);
        await ReadAtAsync(stream, 25 * BlockSize);
        server.AcceptedBearer = server.RefreshedBearer = "rotated-access";
        await Assert.ThrowsAsync<HttpRequestException>(() => ReadAtAsync(stream, 45 * BlockSize));
        Assert.All(server.Requests.Where(request => request.Range is not null), request =>
        {
            Assert.Contains(new("x-profile-id", "profile"), request.Headers);
            Assert.Contains(new("authorization", "Bearer test-access"), request.Headers);
        });
    }

    [Fact]
    public async Task ABusyAnswerIsRetriedAfterRetryAfter()
    {
        using var server = new LoopbackMediaServer(Film);
        using var client = Client(server);
        await using var stream = await OpenFilmAsync(client);
        await ReadAtAsync(stream, 0);
        for (var i = 0; i < 2; i++) server.ScriptedBlockReplies.Enqueue("503 Service Unavailable\r\nRetry-After: 1");
        Assert.Equal(Film[(45 * BlockSize)..(45 * BlockSize + 100)], await ReadAtAsync(stream, 45 * BlockSize));
        Assert.False(stream.LastReadFailed);
    }

    [Fact]
    public async Task AFilmThatIsGoneFailsTheOpenAtOnce()
    {
        using var server = new LoopbackMediaServer(Film)
        {
            ChangeAnswer = (_, answer) => answer with { Status = "404 Not Found", ContentRange = null, ContentLength = 0, Sent = 0 },
        };
        using var client = Client(server);
        await Assert.ThrowsAsync<HttpRequestException>(() => OpenFilmAsync(client).WaitAsync(TimeSpan.FromSeconds(5)));
    }

    [Fact]
    public async Task AWrongRangeNeverReachesThePlayer()
    {
        using var server = new LoopbackMediaServer(Film)
        {
            ChangeAnswer = (_, answer) => answer.Range is { } range && range.StartsWith("bytes=0-", StringComparison.Ordinal)
                ? answer : answer with { ContentRange = $"bytes 1-{answer.ContentLength}/{Film.Length}" },
        };
        using var client = Client(server);
        await using var stream = await OpenFilmAsync(client);
        await Assert.ThrowsAnyAsync<IOException>(() => ReadAtAsync(stream, 45 * BlockSize));
        Assert.True(stream.LastReadFailed);
    }
}
