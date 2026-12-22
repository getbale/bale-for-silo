using System.Net;
using System.Net.Sockets;
using System.Text;
using Bale.Core.Native;
using Bale.Xbox.Services;

namespace Bale.Core.Tests;

public sealed class BaleCorePicturesTests
{
    private static readonly string Folder = Directory.CreateTempSubdirectory("bale-pictures-").FullName;
    /// <summary>The store lives as long as the process, so the tests share it.</summary>
    private static readonly bool Opened = BaleCorePictures.Open(Folder);

    [Fact]
    public async Task APictureIsDownloadedOnceAndThenFound()
    {
        Assert.True(Opened);
        using var server = new PictureServer("200 OK", "picture");
        var uri = new Uri(server.Url("A.WEBP?sig=1"));
        var first = BaleCorePictures.FileAsync(uri, ArtworkIdentity.Of(uri), out var cached);
        Assert.False(cached);
        var path = (await first.WaitAsync(TimeSpan.FromSeconds(10))).Path;
        // Existing artwork caches use this file name: SHA-256 of "127.0.0.1/A.WEBP", 16 bytes.
        Assert.Equal(Path.Combine(Folder, "24D57801C67166307F6D01FB4F90F046.webp"), path);
        Assert.Equal("picture", await File.ReadAllTextAsync(path!));

        // A new signature names the same picture.
        uri = new Uri(server.Url("A.WEBP?sig=2"));
        var second = BaleCorePictures.FileAsync(uri, ArtworkIdentity.Of(uri), out cached);
        Assert.True(cached);
        Assert.True(second.IsCompletedSuccessfully);
        Assert.Equal(path, (await second).Path);
        Assert.Equal(1, server.Requests);
    }

    [Theory]
    [InlineData(404, "404 Not Found")]
    [InlineData(410, "410 Gone")]
    public async Task AMissingPictureKeepsItsStatusWithoutAnotherRequest(int status, string response)
    {
        Assert.True(Opened);
        using var server = new PictureServer(response, "");
        var uri = new Uri(server.Url("b.webp"));
        var identity = $"missing/{status}.webp";
        var missing = BaleCorePictures.FileAsync(uri, identity, out var cached);
        Assert.False(cached);
        var result = await missing.WaitAsync(TimeSpan.FromSeconds(10));
        Assert.Null(result.Path);
        Assert.Equal($"HTTP {status}", result.FailureReason);

        var remembered = BaleCorePictures.FileAsync(uri, identity, out cached);
        Assert.False(cached);
        Assert.True(remembered.IsCompletedSuccessfully);
        Assert.Equal(result, await remembered);
        Assert.Equal(1, server.Requests);
    }

    [Fact]
    public async Task AnUnusableRequestIsNullAtOnce()
    {
        Assert.True(Opened);
        var refused = BaleCorePictures.FileAsync(new Uri("http://127.0.0.1/c.webp"), "", out var cached);
        Assert.False(cached);
        Assert.True(refused.IsCompletedSuccessfully);
        var result = await refused;
        Assert.Null(result.Path);
        Assert.Equal("no answer", result.FailureReason);
    }

    private sealed class PictureServer : IDisposable
    {
        private readonly TcpListener _listener = new(IPAddress.Loopback, 0);
        private readonly byte[] _answer;
        private int _requests;

        public PictureServer(string status, string body)
        {
            _answer = Encoding.ASCII.GetBytes($"HTTP/1.1 {status}\r\nContent-Type: image/webp\r\nContent-Length: {body.Length}\r\nConnection: close\r\n\r\n{body}");
            _listener.Start();
            _ = RunAsync();
        }

        public int Requests => Volatile.Read(ref _requests);
        public string Url(string path) => $"http://127.0.0.1:{((IPEndPoint)_listener.LocalEndpoint).Port}/{path}";
        public void Dispose() => _listener.Stop();

        private async Task RunAsync()
        {
            try
            {
                while (true)
                {
                    using var client = await _listener.AcceptTcpClientAsync();
                    var stream = client.GetStream();
                    using var reader = new StreamReader(stream, Encoding.ASCII, leaveOpen: true);
                    while (await reader.ReadLineAsync() is { Length: > 0 }) { }
                    Interlocked.Increment(ref _requests);
                    await stream.WriteAsync(_answer);
                }
            }
            catch (Exception ex) when (ex is SocketException or ObjectDisposedException or IOException) { }
        }
    }
}
