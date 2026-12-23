using System.Collections.Concurrent;
using System.Net;
using System.Net.Sockets;
using System.Runtime.InteropServices;
using System.Text;
using Bale.Core.Api.Models;
using Bale.Core.Native;
using Bale.Core.Playback;
using Xunit.Abstractions;
using Account = Bale.Core.Auth.Account;
using TokenPair = Bale.Core.Auth.TokenPair;

namespace Bale.Core.Tests;

/// <summary>
/// Slice 11 of the Rust port (docs/rust-port.md): loopback HTTP differential tests comparing
/// Rust-staged PGS <c>.sup</c> window fetches (<see cref="PlaybackMedia.StagePgsSubtitlesAsync"/>)
/// against the C# path (<see cref="PlaybackMedia.GetPgsSubtitlesAsync"/>), covering binary fidelity,
/// viewer headers, 401 refresh-once, 16 MiB caps (Content-Length and chunked), cooperative
/// cancellation, Xbox wiring, and an opt-in 16 MiB memory benchmark.
/// </summary>
public sealed class RustPortPgsStagingDifferentialTests(ITestOutputHelper output)
{
    private const string SupBasePath = "/api/v2/stream/session/subtitles/3.sup";
    private const string SupPlanUrl = SupBasePath + "?file_id=42&windowed=1&position=0&duration=180";

    [DllImport("bale_core", CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern ulong bale_core_debug_heap_bytes();

    [Fact]
    public async Task StagePgsSubtitlesMatchesGetPgsSubtitlesAcrossBinaryPayloads()
    {
        var rng = new Random(1101);
        var randomPayload = new byte[4096];
        rng.NextBytes(randomPayload);
        byte[][] payloads =
        [
            [],
            [0xFF, 0xFE, 0x00, 0x01, 0x00, 0x02],
            [0xFE, 0xFF, 0x00, 0x41, 0x00, 0x42],
            [0xEF, 0xBB, 0xBF, 0x50, 0x47, 0x00, 0x01],
            randomPayload,
        ];

        var index = 0;
        using var server = new LoopbackPgsServer((path, _) =>
        {
            if (path.StartsWith(SupBasePath, StringComparison.Ordinal))
                return (200, payloads[Volatile.Read(ref index)], false);
            return (404, [], false);
        });
        using var client = CreateClient(server);
        var plan = CreatePgsPlan();
        plan.Stream!.Headers = new StreamV3_headers { AdditionalData = { ["X-Stream-Grant"] = "grant" } };
        var media = client.Playback.OpenMedia(plan);
        var source = client.Playback.ResolveSubtitles(plan)!;
        var range = PgsSubtitleRange.At(1500);

        for (var i = 0; i < payloads.Length; i++)
        {
            Volatile.Write(ref index, i);
            var expected = await media.GetPgsSubtitlesAsync(source, range, CancellationToken.None);
            using var staged = await media.StagePgsSubtitlesAsync(source, range, CancellationToken.None);
            var actual = ReadStagedBytes(staged);
            Assert.Equal(expected.Length, staged.Length);
            Assert.Equal(expected, actual);
        }

        Assert.Equal(payloads.Length * 2, server.Requests.Count);
        Assert.All(server.Requests, req =>
        {
            Assert.Equal(SupBasePath + "?file_id=42&windowed=1&position=1470&duration=180", req.Path);
            Assert.Equal("Bearer test-access", req.Headers["authorization"]);
            Assert.Equal("profile", req.Headers["x-profile-id"]);
            Assert.False(req.Headers.ContainsKey("x-stream-grant"));
        });
    }

    [Fact]
    public async Task StagePgsSubtitlesRefreshesBearerOnceOn401()
    {
        var supBytes = new byte[] { 0x50, 0x47, 0x00, 0x01, 0xFF, 0xFE };
        var refreshCount = 0;

        using var server = new LoopbackPgsServer((path, headers) =>
        {
            if (path == "/api/v2/auth/refresh")
            {
                Interlocked.Increment(ref refreshCount);
                return (200, Encoding.UTF8.GetBytes("""{"access_token":"fresh-access","refresh_token":"fresh-refresh","expires_in":3600}"""), false);
            }
            if (path.StartsWith(SupBasePath, StringComparison.Ordinal))
            {
                return headers.TryGetValue("authorization", out var auth) && auth == "Bearer fresh-access"
                    ? (200, supBytes, false)
                    : (401, [], false);
            }
            return (404, [], false);
        });
        using var client = CreateClient(server);
        var plan = CreatePgsPlan();
        var media = client.Playback.OpenMedia(plan);
        var source = client.Playback.ResolveSubtitles(plan)!;

        using var staged = await media.StagePgsSubtitlesAsync(source, PgsSubtitleRange.At(1500), CancellationToken.None);
        Assert.Equal(supBytes, ReadStagedBytes(staged));
        Assert.Equal(1, refreshCount);
    }

    [Fact]
    public async Task StagePgsSubtitlesThrowsUnauthorizedAfterSecond401()
    {
        var refreshCount = 0;
        using var server = new LoopbackPgsServer((path, _) =>
        {
            if (path == "/api/v2/auth/refresh")
            {
                Interlocked.Increment(ref refreshCount);
                return (200, Encoding.UTF8.GetBytes("""{"access_token":"still-rejected","refresh_token":"fresh-refresh","expires_in":3600}"""), false);
            }
            if (path.StartsWith(SupBasePath, StringComparison.Ordinal)) return (401, [], false);
            return (404, [], false);
        });
        using var client = CreateClient(server);
        var plan = CreatePgsPlan();
        var media = client.Playback.OpenMedia(plan);
        var source = client.Playback.ResolveSubtitles(plan)!;

        var ex = await Assert.ThrowsAsync<HttpRequestException>(
            () => media.StagePgsSubtitlesAsync(source, PgsSubtitleRange.At(1500), CancellationToken.None));
        Assert.Equal(HttpStatusCode.Unauthorized, ex.StatusCode);
        Assert.Equal(1, refreshCount);
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task StagePgsSubtitlesCapsContentLengthAndChunkedResponses(bool chunked)
    {
        var oversized = new byte[PgsSubtitleRange.MaxBytes + 1];
        using var server = new LoopbackPgsServer((path, _) =>
            path.StartsWith(SupBasePath, StringComparison.Ordinal)
                ? (200, oversized, chunked)
                : (404, [], false));
        using var client = CreateClient(server);
        var plan = CreatePgsPlan();
        var media = client.Playback.OpenMedia(plan);
        var source = client.Playback.ResolveSubtitles(plan)!;

        await Assert.ThrowsAsync<InvalidDataException>(
            () => media.StagePgsSubtitlesAsync(source, PgsSubtitleRange.At(1500), CancellationToken.None));
    }

    [Fact]
    public async Task CancelledStagePgsSubtitlesAbortsMidFetch()
    {
        var entered = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        var release = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);

        using var server = new LoopbackPgsServer((path, _) =>
        {
            if (path.StartsWith(SupBasePath, StringComparison.Ordinal))
            {
                entered.TrySetResult();
                release.Task.Wait(TimeSpan.FromSeconds(5));
                return (200, [0x50, 0x47], false);
            }
            return (404, [], false);
        });
        using var client = CreateClient(server);
        var plan = CreatePgsPlan();
        var media = client.Playback.OpenMedia(plan);
        var source = client.Playback.ResolveSubtitles(plan)!;

        using var cts = new CancellationTokenSource();
        var task = media.StagePgsSubtitlesAsync(source, PgsSubtitleRange.At(1500), cts.Token, timeoutSeconds: 5);
        await entered.Task.WaitAsync(TimeSpan.FromSeconds(5));
        cts.Cancel();
        release.TrySetResult();

        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => task);
    }

    [Fact]
    public async Task StagePgsSubtitlesRejectsNonBitmapSource()
    {
        using var server = new LoopbackPgsServer((_, _) => (200, [], false));
        using var client = CreateClient(server);
        var plan = PlaybackMediaTestSupport.Plan();
        plan.Subtitle = new SubtitleDecisionV3
        {
            Mode = "render",
            TrackId = "file:42:subtitle:0",
            Artifact = new SubtitleArtifactV3 { Url = "/api/v2/stream/session/subtitles/0.ass?file_id=42", Format = "ass", MimeType = "text/x-ssa" },
        };
        var media = client.Playback.OpenMedia(plan);
        var source = client.Playback.ResolveSubtitles(plan)!;

        await Assert.ThrowsAsync<ArgumentException>(
            () => media.StagePgsSubtitlesAsync(source, PgsSubtitleRange.At(0), CancellationToken.None));
    }

    [Fact]
    public void PlayerPageStagesPgsNativelyAndDecodesWithoutManagedCopy()
    {
        var pgsPage = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "xbox-src", "PlayerPage.PgsSubtitles.cs"))
            .ReplaceLineEndings("\n");
        Assert.Contains("using var data = await media.Transport.StagePgsSubtitlesAsync(source, range, token, SubtitleFetchSeconds)", pgsPage);
        Assert.Contains("return PgsSubtitleWindow.Decode(data, range, width, height);", pgsPage);

        var pgsWindow = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "xbox-src", "Services", "PgsSubtitleWindow.cs"))
            .ReplaceLineEndings("\n");
        Assert.Contains("internal static PgsSubtitleWindow Decode(StagedPgsWindow data, PgsSubtitleRange range, uint videoWidth, uint videoHeight)", pgsWindow);
        Assert.Contains("data.WithBytes((bytes, length) =>", pgsWindow);
        Assert.Contains("bale_sub_pgs_decode(bytes, length, endMs, videoWidth, videoHeight, &handle)", pgsWindow);
    }

    /// <summary>
    /// Opt-in 16 MiB PGS <c>.sup</c> window benchmark comparing C# <see cref="PlaybackMedia.GetPgsSubtitlesAsync"/>
    /// against Rust <see cref="PlaybackMedia.StagePgsSubtitlesAsync"/>. Skipped by default to keep the normal
    /// test suite fast; run with <c>BALE_SUBTITLE_BENCH=1 dotnet test --filter PgsStagingMemoryBenchmark</c>.
    /// </summary>
    [Fact]
    public async Task PgsStagingMemoryBenchmark()
    {
        if (Environment.GetEnvironmentVariable("BALE_SUBTITLE_BENCH") != "1") return;

        BaleCoreNative.EnsureLoaded();
        var windowBytes = new byte[PgsSubtitleRange.MaxBytes];
        new Random(1102).NextBytes(windowBytes);

        using var server = new LoopbackPgsServer((path, _) =>
            path.StartsWith(SupBasePath, StringComparison.Ordinal)
                ? (200, windowBytes, false)
                : (404, [], false));
        using var client = CreateClient(server);
        var plan = CreatePgsPlan();
        var media = client.Playback.OpenMedia(plan);
        var source = client.Playback.ResolveSubtitles(plan)!;
        var range = PgsSubtitleRange.At(1500);

        // Warm up connections & JIT.
        using (var warm = await media.StagePgsSubtitlesAsync(source, range, CancellationToken.None))
        {
            Assert.Equal(windowBytes.Length, warm.Length);
        }

        // --- Before: C# GetPgsSubtitlesAsync ---
        GC.Collect();
        GC.WaitForPendingFinalizers();
        GC.Collect();
        var csAllocBefore = GC.GetTotalAllocatedBytes(precise: true);
        var csMemBefore = GC.GetTotalMemory(forceFullCollection: true);
        var csBytes = await media.GetPgsSubtitlesAsync(source, range, CancellationToken.None);
        var csAllocDelta = GC.GetTotalAllocatedBytes(precise: true) - csAllocBefore;
        GC.Collect();
        GC.WaitForPendingFinalizers();
        GC.Collect();
        var csRetained = GC.GetTotalMemory(forceFullCollection: true) - csMemBefore;
        Assert.Equal(windowBytes.Length, csBytes.Length);
        GC.KeepAlive(csBytes);
        csBytes = null!;

        // --- After: Rust StagePgsSubtitlesAsync ---
        GC.Collect();
        GC.WaitForPendingFinalizers();
        GC.Collect();
        var rsAllocBefore = GC.GetTotalAllocatedBytes(precise: true);
        var rsMemBefore = GC.GetTotalMemory(forceFullCollection: true);
        var nativeBefore = bale_core_debug_heap_bytes();
        ulong nativePeak = nativeBefore;
        using var sampleCts = new CancellationTokenSource();
        var sampler = Task.Run(() =>
        {
            while (!sampleCts.IsCancellationRequested)
            {
                var cur = bale_core_debug_heap_bytes();
                if (cur > nativePeak) nativePeak = cur;
                Thread.SpinWait(200);
            }
        });
        using (var staged = await media.StagePgsSubtitlesAsync(source, range, CancellationToken.None))
        {
            sampleCts.Cancel();
            await sampler;
            var rsAllocDelta = GC.GetTotalAllocatedBytes(precise: true) - rsAllocBefore;
            var rsRetained = Math.Max(0, GC.GetTotalMemory(forceFullCollection: true) - rsMemBefore);
            var nativeLive = bale_core_debug_heap_bytes();
            Assert.Equal(windowBytes.Length, staged.Length);

            var line = $"PGS_BENCH window={windowBytes.Length / (1024.0 * 1024.0):F2}MiB | "
                + $"C# alloc={csAllocDelta / (1024.0 * 1024.0):F2}MiB retained={csRetained / (1024.0 * 1024.0):F2}MiB | "
                + $"Rust managed_alloc={rsAllocDelta / (1024.0 * 1024.0):F3}MiB managed_retained={rsRetained / (1024.0 * 1024.0):F3}MiB "
                + $"native_live={(nativeLive > nativeBefore ? nativeLive - nativeBefore : 0) / (1024.0 * 1024.0):F2}MiB "
                + $"native_peak={(nativePeak > nativeBefore ? nativePeak - nativeBefore : 0) / (1024.0 * 1024.0):F2}MiB";
            output.WriteLine(line);
            Console.WriteLine(line);
        }
        var nativeAfterDispose = bale_core_debug_heap_bytes();
        var afterLine = $"PGS_BENCH after_dispose native_delta={(nativeAfterDispose > nativeBefore ? nativeAfterDispose - nativeBefore : 0) / (1024.0 * 1024.0):F3}MiB";
        output.WriteLine(afterLine);
        Console.WriteLine(afterLine);
    }

    private static unsafe byte[] ReadStagedBytes(StagedPgsWindow staged) =>
        staged.WithBytes((ptr, len) =>
        {
            var data = new byte[checked((int)len)];
            if (data.Length > 0) new ReadOnlySpan<byte>(ptr, data.Length).CopyTo(data);
            return data;
        });

    private static SiloClient CreateClient(LoopbackPgsServer server)
    {
        var client = new SiloClient(server.Uri, PlaybackTestSupport.Identity);
        client.SignIn(new TokenPair
        {
            AccessToken = "test-access",
            RefreshToken = "test-refresh",
            ExpiresIn = 3600,
            User = new Account { Id = "account" },
        }, profileId: "profile", profileToken: "test-profile-proof");
        return client;
    }

    private static PlaybackPlan CreatePgsPlan()
    {
        var plan = PlaybackMediaTestSupport.Plan();
        plan.Subtitle = new SubtitleDecisionV3
        {
            Mode = "render",
            TrackId = "file:42:subtitle:3",
            Artifact = new SubtitleArtifactV3 { Url = SupPlanUrl, Format = "sup", MimeType = "application/octet-stream", TimingOriginSeconds = 0 },
        };
        return plan;
    }

    private sealed class LoopbackPgsServer : IDisposable
    {
        private readonly TcpListener _listener;
        private readonly Func<string, Dictionary<string, string>, (int Status, byte[] Body, bool Chunked)> _handler;
        private readonly CancellationTokenSource _cts = new();
        private readonly Task _loop;

        public Uri Uri { get; }
        public ConcurrentQueue<(string Path, Dictionary<string, string> Headers)> Requests { get; } = new();

        public LoopbackPgsServer(Func<string, Dictionary<string, string>, (int Status, byte[] Body, bool Chunked)> handler)
        {
            _handler = handler;
            _listener = new TcpListener(IPAddress.Loopback, 0);
            _listener.Start();
            Uri = new Uri($"http://127.0.0.1:{((IPEndPoint)_listener.LocalEndpoint).Port}");
            _loop = Task.Run(AcceptLoopAsync);
        }

        private async Task AcceptLoopAsync()
        {
            while (!_cts.IsCancellationRequested)
            {
                TcpClient client;
                try { client = await _listener.AcceptTcpClientAsync(_cts.Token).ConfigureAwait(false); }
                catch { break; }
                _ = Task.Run(() => HandleClientAsync(client));
            }
        }

        private async Task HandleClientAsync(TcpClient client)
        {
            using (client)
            {
                await using var stream = client.GetStream();
                using var reader = new StreamReader(stream, Encoding.ASCII, leaveOpen: true);
                while (!_cts.IsCancellationRequested)
                {
                    string? requestLine;
                    try { requestLine = await reader.ReadLineAsync(_cts.Token).ConfigureAwait(false); }
                    catch { break; }
                    if (string.IsNullOrEmpty(requestLine)) break;
                    var parts = requestLine.Split(' ');
                    var path = parts.Length > 1 ? parts[1] : "/";
                    var headers = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
                    int contentLength = 0;
                    while (true)
                    {
                        var line = await reader.ReadLineAsync(_cts.Token).ConfigureAwait(false);
                        if (string.IsNullOrEmpty(line)) break;
                        var colon = line.IndexOf(':');
                        if (colon > 0)
                        {
                            var name = line[..colon].Trim();
                            var value = line[(colon + 1)..].Trim();
                            headers[name] = value;
                            if (name.Equals("Content-Length", StringComparison.OrdinalIgnoreCase))
                                int.TryParse(value, out contentLength);
                        }
                    }
                    if (contentLength > 0)
                    {
                        var discard = new char[contentLength];
                        var read = 0;
                        while (read < contentLength)
                        {
                            var n = await reader.ReadAsync(discard, read, contentLength - read).ConfigureAwait(false);
                            if (n == 0) break;
                            read += n;
                        }
                    }
                    Requests.Enqueue((path, headers));
                    var (status, body, chunked) = _handler(path, headers);
                    var statusText = status switch { 200 => "OK", 401 => "Unauthorized", 404 => "Not Found", _ => "Error" };
                    var contentType = path == "/api/v2/auth/refresh" ? "application/json" : "application/octet-stream";
                    try
                    {
                        if (chunked)
                        {
                            var responseHead = Encoding.ASCII.GetBytes(
                                $"HTTP/1.1 {status} {statusText}\r\nContent-Type: {contentType}\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n");
                            await stream.WriteAsync(responseHead, _cts.Token).ConfigureAwait(false);
                            const int chunkSize = 64 * 1024;
                            var offset = 0;
                            while (offset < body.Length)
                            {
                                var take = Math.Min(chunkSize, body.Length - offset);
                                var chunkHead = Encoding.ASCII.GetBytes($"{take:X}\r\n");
                                await stream.WriteAsync(chunkHead, _cts.Token).ConfigureAwait(false);
                                await stream.WriteAsync(body.AsMemory(offset, take), _cts.Token).ConfigureAwait(false);
                                await stream.WriteAsync("\r\n"u8.ToArray(), _cts.Token).ConfigureAwait(false);
                                offset += take;
                            }
                            await stream.WriteAsync("0\r\n\r\n"u8.ToArray(), _cts.Token).ConfigureAwait(false);
                        }
                        else
                        {
                            var responseHead = Encoding.ASCII.GetBytes(
                                $"HTTP/1.1 {status} {statusText}\r\nContent-Type: {contentType}\r\nContent-Length: {body.Length}\r\nConnection: close\r\n\r\n");
                            await stream.WriteAsync(responseHead, _cts.Token).ConfigureAwait(false);
                            if (body.Length > 0) await stream.WriteAsync(body, _cts.Token).ConfigureAwait(false);
                        }
                        await stream.FlushAsync(_cts.Token).ConfigureAwait(false);
                    }
                    catch { }
                    break;
                }
            }
        }

        public void Dispose()
        {
            _cts.Cancel();
            _listener.Stop();
            try { _loop.Wait(TimeSpan.FromSeconds(2)); } catch { }
            _cts.Dispose();
        }
    }
}
