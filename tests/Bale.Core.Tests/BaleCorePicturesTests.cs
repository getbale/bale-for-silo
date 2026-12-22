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
        var first = BaleCorePictures.FileAsync(uri.AbsoluteUri, ArtworkIdentity.Of(uri), out var cached);
        Assert.False(cached);
        var path = await first.WaitAsync(TimeSpan.FromSeconds(10));
        // Artwork.HasDiskCopy looks for the file under this name.
        Assert.Equal(Path.Combine(Folder, ArtworkIdentity.CacheKey(uri)), path);
        Assert.Equal("picture", await File.ReadAllTextAsync(path!));

        // A new signature names the same picture.
        uri = new Uri(server.Url("A.WEBP?sig=2"));
        var second = BaleCorePictures.FileAsync(uri.AbsoluteUri, ArtworkIdentity.Of(uri), out cached);
        Assert.True(cached);
        Assert.True(second.IsCompletedSuccessfully);
        Assert.Equal(path, await second);
        Assert.Equal(1, server.Requests);
    }

    [Fact]
    public async Task AMissingPictureIsNull()
    {
        Assert.True(Opened);
        using var server = new PictureServer("404 Not Found", "");
        var missing = BaleCorePictures.FileAsync(server.Url("b.webp"), "host/b.webp", out var cached);
        Assert.False(cached);
        Assert.Null(await missing.WaitAsync(TimeSpan.FromSeconds(10)));
    }

    [Fact]
    public async Task AnUnusableRequestIsNullAtOnce()
    {
        Assert.True(Opened);
        var refused = BaleCorePictures.FileAsync("http://127.0.0.1/c.webp", "", out var cached);
        Assert.False(cached);
        Assert.True(refused.IsCompletedSuccessfully);
        Assert.Null(await refused);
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
