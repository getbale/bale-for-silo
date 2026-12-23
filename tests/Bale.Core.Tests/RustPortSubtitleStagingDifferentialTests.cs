using System.Collections.Concurrent;
using System.Net;
using System.Net.Sockets;
using System.Runtime.InteropServices;
using System.Text;
using Bale.Core.Api.Models;
using Bale.Core.Native;
using Bale.Core.Playback;
using Bale.Core.Tests.Reference;
using Xunit.Abstractions;
using Account = Bale.Core.Auth.Account;
using TokenPair = Bale.Core.Auth.TokenPair;

namespace Bale.Core.Tests;

/// <summary>
/// Slice 10 of the Rust port (docs/rust-port.md): differential tests comparing the Rust subtitle
/// staging port against the original C# implementations, plus loopback HTTP tests for native fetch,
/// 401 refresh-once, non-fatal font errors, cancellation cleanup, and an opt-in 46 MiB memory benchmark.
/// </summary>
public sealed class RustPortSubtitleStagingDifferentialTests(ITestOutputHelper output)
{
    private const string AssUrl = "/api/v2/stream/session/subtitles/3.ass?file_id=42";
    private const string FontsUrl = "/api/v2/stream/session/subtitles/3/fonts?file_id=42";

    [DllImport("bale_core", CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern ulong bale_core_debug_heap_bytes();

    [Fact]
    public void TextNormalizationMatchesReferenceAcrossRandomInputs()
    {
        var rng = new Random(1001);
        byte[][] prefixes = [[], [0xEF, 0xBB, 0xBF], [0xFF, 0xFE], [0xFE, 0xFF], [0xEF, 0xBB], [0xFF], [0xFE]];
        for (var i = 0; i < 600; i++)
        {
            var prefix = prefixes[rng.Next(prefixes.Length)];
            var bodyLen = rng.Next(0, 64);
            var body = new byte[bodyLen];
            rng.NextBytes(body);
            // Bias some UTF-16 cases toward valid surrogate pairs and unpaired surrogates.
            if (prefix is [0xFF, 0xFE] or [0xFE, 0xFF] && i % 3 == 0)
            {
                var be = prefix[0] == 0xFE;
                var units = new List<ushort>();
                for (var u = 0; u < rng.Next(0, 16); u++)
                {
                    units.Add(rng.Next(5) switch
                    {
                        0 => (ushort)rng.Next(0x20, 0x7E),
                        1 => (ushort)rng.Next(0xD800, 0xDC00), // high surrogate (possibly unpaired)
                        2 => (ushort)rng.Next(0xDC00, 0xE000), // low surrogate
                        3 => 0x00E9, // 'é'
                        _ => (ushort)rng.Next(0, 0xFFFF),
                    });
                }
                var buf = new byte[units.Count * 2 + (rng.Next(2) == 0 ? 1 : 0)];
                for (var u = 0; u < units.Count; u++)
                {
                    buf[u * 2] = be ? (byte)(units[u] >> 8) : (byte)(units[u] & 0xFF);
                    buf[u * 2 + 1] = be ? (byte)(units[u] & 0xFF) : (byte)(units[u] >> 8);
                }
                if (buf.Length % 2 == 1) buf[^1] = (byte)rng.Next(0, 256);
                body = buf;
            }
            var input = new byte[prefix.Length + body.Length];
            Buffer.BlockCopy(prefix, 0, input, 0, prefix.Length);
            Buffer.BlockCopy(body, 0, input, prefix.Length, body.Length);

            var expected = PlaybackSubtitleTextReference.ToUtf8(input);
            var actual = PlaybackSubtitleText.ToUtf8(input);
            Assert.Equal(expected, actual);
            if (ReferenceEquals(expected, input)) Assert.Same(input, actual);
        }
    }

    [Fact]
    public void FontBundleParsingMatchesReferenceAcrossRandomInputs()
    {
        var rng = new Random(1002);
        for (var i = 0; i < 400; i++)
        {
            var json = BuildRandomBundleJson(rng, i);
            var bytes = Encoding.UTF8.GetBytes(json);

            IReadOnlyList<SubtitleFont>? expected = null;
            Exception? expectedEx = null;
            try { expected = SubtitleFontBundleReference.Parse(bytes); }
            catch (Exception ex) { expectedEx = ex; }

            IReadOnlyList<SubtitleFont>? actual = null;
            Exception? actualEx = null;
            try { actual = SubtitleFontBundle.Parse(bytes); }
            catch (Exception ex) { actualEx = ex; }

            if (expectedEx is not null)
            {
                Assert.IsType<InvalidDataException>(actualEx);
                Assert.Equal(expectedEx.Message, actualEx!.Message);
            }
            else
            {
                Assert.Null(actualEx);
                Assert.Equal(expected!.Count, actual!.Count);
                for (var f = 0; f < expected.Count; f++)
                {
                    Assert.Equal(expected[f].Name, actual[f].Name);
                    Assert.Equal(expected[f].Data, actual[f].Data);
                }
            }
        }
    }

    private static string BuildRandomBundleJson(Random rng, int seed)
    {
        if (seed % 25 == 0) return """{"items":[{"name":"secret-font","data":""" + (seed % 50 == 0 ? "" : "\"AQID\"");
        if (seed % 25 == 1) return "{}";
        if (seed % 25 == 2) return "[]";
        if (seed % 25 == 3) return """{"items":null}""";
        if (seed % 25 == 4) return "\"scalar\"";
        if (seed % 25 == 5) return "123.45e-2";
        if (seed % 25 == 6) return "true";

        var sb = new StringBuilder();
        var wrapped = rng.Next(2) == 0;
        if (wrapped)
        {
            sb.Append('{');
            if (rng.Next(2) == 0) sb.Append("\"count\":99,\"nested\":{\"a\":[1,true,null,\"x\"]},");
            sb.Append(rng.Next(4) == 0 ? "\"\\u0069tems\":[" : "\"items\":[");
        }
        else sb.Append('[');

        var count = rng.Next(0, 40);
        for (var i = 0; i < count; i++)
        {
            if (i > 0) sb.Append(',');
            switch (rng.Next(8))
            {
                case 0:
                    sb.Append("42");
                    break;
                case 1:
                    sb.Append("null");
                    break;
                case 2:
                    sb.Append("{\"name\":\"empty\",\"data\":\"\"}");
                    break;
                case 3:
                    sb.Append("{\"name\":\"bad\",\"data\":\"!!!not-b64!!!\"}");
                    break;
                case 4:
                    sb.Append("{\"name\":\"no-data\",\"extra\":[1,2]}");
                    break;
                default:
                    var payload = new byte[rng.Next(1, 64)];
                    rng.NextBytes(payload);
                    var b64 = Convert.ToBase64String(payload);
                    if (rng.Next(3) == 0) b64 = b64.Replace("/", "\\/");
                    var name = rng.Next(5) == 0 ? null : $"Font\\/{i}_\\u00E9.ttf";
                    sb.Append('{');
                    var dataFirst = rng.Next(2) == 0;
                    if (dataFirst)
                    {
                        sb.Append("\"data\":\"").Append(b64).Append('"');
                        if (name is not null) sb.Append(",\"name\":\"").Append(name).Append('"');
                    }
                    else
                    {
                        if (name is not null) sb.Append("\"name\":\"").Append(name).Append("\",");
                        sb.Append("\"data\":\"").Append(b64).Append('"');
                    }
                    sb.Append('}');
                    break;
            }
        }
        sb.Append(']');
        if (wrapped)
        {
            if (rng.Next(3) == 0) sb.Append(",\"items\":[{\"name\":\"second\",\"data\":\"AQ==\"}]");
            sb.Append('}');
        }
        return sb.ToString();
    }

    [Fact]
    public async Task StageSubtitleFetchesTextAndFontsWithViewerHeadersAndNoStreamHeaders()
    {
        byte[] textBytes = [0xEF, 0xBB, 0xBF, .. Encoding.UTF8.GetBytes("[Script Info]\nTitle: Test\n")];
        var fontPayload = new byte[] { 10, 20, 30, 40, 50 };
        var fontJson = Encoding.UTF8.GetBytes($$"""{"items":[{"name":"Test.ttf","data":"{{Convert.ToBase64String(fontPayload)}}"}]}""");

        using var server = new LoopbackSubtitleServer((path, _) => path switch
        {
            AssUrl => (200, textBytes),
            FontsUrl => (200, fontJson),
            _ => (404, []),
        });
        using var client = CreateClient(server);
        var plan = CreatePlan();
        plan.Stream!.Headers = new() { ["X-Stream-Grant"] = "grant" };
        var media = client.Playback.OpenMedia(plan);
        var source = client.Playback.ResolveSubtitles(plan)!;

        Exception? fontFailure = null;
        using var staged = await media.StageSubtitleAsync(source, CancellationToken.None, onFontFailure: ex => fontFailure = ex);

        Assert.Null(fontFailure);
        Assert.Equal("[Script Info]\nTitle: Test\n", ReadStagedText(staged));
        Assert.Equal(1, staged.FontCount);
        var (name, data) = ReadStagedFont(staged, 0);
        Assert.Equal("Test.ttf", name);
        Assert.Equal(fontPayload, data);

        Assert.Equal(2, server.Requests.Count);
        Assert.All(server.Requests, req =>
        {
            Assert.Equal("Bearer test-access", req.Headers["authorization"]);
            Assert.Equal("profile", req.Headers["x-profile-id"]);
            Assert.False(req.Headers.ContainsKey("x-stream-grant"));
        });
    }

    [Fact]
    public async Task StageSubtitleRefreshesBearerOnceOn401()
    {
        var textBytes = Encoding.UTF8.GetBytes("[Script Info]\n");
        var refreshCount = 0;

        using var server = new LoopbackSubtitleServer((path, headers) =>
        {
            if (path == "/api/v2/auth/refresh")
            {
                Interlocked.Increment(ref refreshCount);
                return (200, Encoding.UTF8.GetBytes("""{"access_token":"fresh-access","refresh_token":"fresh-refresh","expires_in":3600}"""));
            }
            if (path == AssUrl)
            {
                return headers.TryGetValue("authorization", out var auth) && auth == "Bearer fresh-access"
                    ? (200, textBytes)
                    : (401, []);
            }
            return (404, []);
        });
        using var client = CreateClient(server);
        var plan = CreatePlan(fonts: null);
        var media = client.Playback.OpenMedia(plan);
        var source = client.Playback.ResolveSubtitles(plan)!;

        using var staged = await media.StageSubtitleAsync(source, CancellationToken.None);
        Assert.Equal("[Script Info]\n", ReadStagedText(staged));
        Assert.Equal(1, refreshCount);
    }

    [Fact]
    public async Task ATrackWithoutAFontBundleAsksForNoneAndAMissingScriptThrows()
    {
        var script = (Status: 200, Body: "[Script Info]\n"u8.ToArray());
        using var server = new LoopbackSubtitleServer((_, _) => script);
        using var client = CreateClient(server);
        var plan = CreatePlan(fonts: null);
        var media = client.Playback.OpenMedia(plan);
        var source = client.Playback.ResolveSubtitles(plan)!;

        using (var staged = await media.StageSubtitleAsync(source, CancellationToken.None)) Assert.Equal(0, staged.FontCount);
        Assert.Equal(AssUrl, Assert.Single(server.Requests).Path);

        script = (404, "{}"u8.ToArray());
        var error = await Assert.ThrowsAsync<HttpRequestException>(() => media.StageSubtitleAsync(source, CancellationToken.None));
        Assert.Equal(HttpStatusCode.NotFound, error.StatusCode);
        Assert.Equal(2, server.Requests.Count);
    }

    [Fact]
    public async Task StageSubtitleRejectsABitmapSource()
    {
        using var server = new LoopbackSubtitleServer((_, _) => (200, []));
        using var client = CreateClient(server);
        var media = client.Playback.OpenMedia(CreatePlan());
        var images = new PlaybackSubtitleSource(new Uri(server.Uri, "/api/v2/stream/session/subtitles/3.sup?file_id=42"),
            PlaybackSubtitleSource.Pgs, "render", 0, null);
        await Assert.ThrowsAsync<ArgumentException>(() => media.StageSubtitleAsync(images, CancellationToken.None));
        Assert.Empty(server.Requests);
    }

    [Fact]
    public async Task StageSubtitleKeepsScriptWhenFontBundleFails()
    {
        var textBytes = Encoding.UTF8.GetBytes("[Script Info]\n");
        using var server = new LoopbackSubtitleServer((path, _) => path switch
        {
            AssUrl => (200, textBytes),
            FontsUrl => (500, []),
            _ => (404, []),
        });
        using var client = CreateClient(server);
        var plan = CreatePlan();
        var media = client.Playback.OpenMedia(plan);
        var source = client.Playback.ResolveSubtitles(plan)!;

        Exception? fontFailure = null;
        using var staged = await media.StageSubtitleAsync(source, CancellationToken.None, onFontFailure: ex => fontFailure = ex);

        Assert.NotNull(fontFailure);
        Assert.Equal("[Script Info]\n", ReadStagedText(staged));
        Assert.Equal(0, staged.FontCount);
    }

    [Fact]
    public async Task CancelledStageSubtitleAbortsMidFetch()
    {
        var textBytes = new byte[256 * 1024];
        Array.Fill(textBytes, (byte)'A');
        var fontEntered = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        var releaseServer = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);

        using var server = new LoopbackSubtitleServer((path, _) =>
        {
            if (path == AssUrl) return (200, textBytes);
            if (path == FontsUrl)
            {
                fontEntered.TrySetResult();
                releaseServer.Task.Wait(TimeSpan.FromSeconds(5));
                return (200, Encoding.UTF8.GetBytes("[]"));
            }
            return (404, []);
        });
        using var client = CreateClient(server);
        var plan = CreatePlan();
        var media = client.Playback.OpenMedia(plan);
        var source = client.Playback.ResolveSubtitles(plan)!;

        using var cts = new CancellationTokenSource();
        var task = media.StageSubtitleAsync(source, cts.Token, timeoutSeconds: 5);
        await fontEntered.Task.WaitAsync(TimeSpan.FromSeconds(5));
        cts.Cancel();
        releaseServer.TrySetResult();

        // Rust drops the already-fetched text buffer on Err(Cancelled) and returns no handle.
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => task);
    }

    [Fact]
    public void PlayerPageStagesNativelyDisposesPayloadAndSkipsRemountFontReadd()
    {
        var source = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "PlayerPage.Subtitles.cs.txt"))
            .ReplaceLineEndings("\n");
        var loadStart = source.IndexOf("private async Task LoadPlanSubtitlesAsync(", StringComparison.Ordinal);
        var loadEnd = source.IndexOf("internal int LoadSubtitles(", loadStart, StringComparison.Ordinal);
        var loadBody = source[loadStart..loadEnd];

        Assert.Contains("transport.StageSubtitleAsync(source, token, SubtitleFetchSeconds", loadBody);
        Assert.Contains("SetSubtitlePayload(payload);", loadBody);
        Assert.Contains("payload.Dispose();", loadBody);
        Assert.Contains("var addFonts = !ReferenceEquals(_subtitleFontsOverlay, overlay) || _subtitleFontsKey != loading.Key;", loadBody);
        Assert.Contains("if (addFonts)\n                    for (var i = 0; i < loading.Stage.FontCount; i++) overlay.AddFont(loading.Stage, i);", loadBody);
        Assert.Contains("_subtitleFontsOverlay = overlay;", loadBody);
        Assert.Contains("_subtitleFontsKey = loading.Key;", loadBody);

        var clearStart = source.IndexOf("private void ClearSubtitles()", StringComparison.Ordinal);
        var disposeStart = source.IndexOf("private void DisposeSubtitles(", clearStart, StringComparison.Ordinal);
        var clearBody = source[clearStart..disposeStart];
        Assert.DoesNotContain("_subtitleFontsOverlay = null;", clearBody);

        var disposeEnd = source.IndexOf("#if DEBUG_SERVER", disposeStart, StringComparison.Ordinal);
        var disposeBody = source[disposeStart..disposeEnd];
        Assert.Contains("_subtitleFontsOverlay = null;", disposeBody);
        Assert.Contains("_subtitleFontsKey = null;", disposeBody);
        Assert.True(disposeBody.IndexOf("overlay.Dispose", StringComparison.Ordinal)
            < disposeBody.IndexOf("SetSubtitlePayload(null);", StringComparison.Ordinal));
    }

    /// <summary>
    /// Opt-in 46 MiB font-bundle + 2 MiB ASS benchmark of StageSubtitleAsync. Skipped by default to keep
    /// the normal test suite fast; run with
    /// <c>BALE_SUBTITLE_BENCH=1 dotnet test --filter SubtitleStagingMemoryBenchmark</c>.
    /// </summary>
    [Fact]
    public async Task SubtitleStagingMemoryBenchmark()
    {
        if (Environment.GetEnvironmentVariable("BALE_SUBTITLE_BENCH") != "1") return;

        BaleCoreNative.EnsureLoaded();
        var textBytes = new byte[2 * 1024 * 1024];
        Array.Fill(textBytes, (byte)'A');

        // 32 fonts * 1 MiB = 32 MiB decoded (~42.7 MiB base64 JSON on the wire, near the 46 MiB cap).
        const int fontCount = 32;
        const int fontSize = 1024 * 1024;
        var fontRaw = new byte[fontSize];
        new Random(42).NextBytes(fontRaw);
        var fontB64 = Convert.ToBase64String(fontRaw);
        var sb = new StringBuilder(45 * 1024 * 1024);
        sb.Append("{\"items\":[");
        for (var i = 0; i < fontCount; i++)
        {
            if (i > 0) sb.Append(',');
            sb.Append("{\"name\":\"Font").Append(i).Append(".ttf\",\"data\":\"").Append(fontB64).Append("\"}");
        }
        sb.Append("]}");
        var fontJson = Encoding.UTF8.GetBytes(sb.ToString());
        sb.Clear();

        using var server = new LoopbackSubtitleServer((path, _) => path switch
        {
            AssUrl => (200, textBytes),
            FontsUrl => (200, fontJson),
            _ => (404, []),
        });
        using var client = CreateClient(server);
        var plan = CreatePlan();
        var media = client.Playback.OpenMedia(plan);
        var source = client.Playback.ResolveSubtitles(plan)!;

        // Warm up connections & JIT.
        using (var warm = await media.StageSubtitleAsync(source, CancellationToken.None))
        {
            Assert.Equal(fontCount, warm.FontCount);
        }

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
        using (var staged = await media.StageSubtitleAsync(source, CancellationToken.None))
        {
            sampleCts.Cancel();
            await sampler;
            var rsAllocDelta = GC.GetTotalAllocatedBytes(precise: true) - rsAllocBefore;
            var rsRetained = Math.Max(0, GC.GetTotalMemory(forceFullCollection: true) - rsMemBefore);
            var nativeLive = bale_core_debug_heap_bytes();
            Assert.Equal(textBytes.Length, staged.TextLength);
            Assert.Equal(fontCount, staged.FontCount);

            var line = $"BENCH wire_json={fontJson.Length / (1024.0 * 1024.0):F2}MiB text={textBytes.Length / (1024.0 * 1024.0):F2}MiB | "
                + $"Rust managed_alloc={rsAllocDelta / (1024.0 * 1024.0):F3}MiB managed_retained={rsRetained / (1024.0 * 1024.0):F3}MiB "
                + $"native_live={(nativeLive > nativeBefore ? nativeLive - nativeBefore : 0) / (1024.0 * 1024.0):F2}MiB "
                + $"native_peak={(nativePeak > nativeBefore ? nativePeak - nativeBefore : 0) / (1024.0 * 1024.0):F2}MiB";
            output.WriteLine(line);
            Console.WriteLine(line);
        }
        var nativeAfterDispose = bale_core_debug_heap_bytes();
        var afterLine = $"BENCH after_dispose native_delta={(nativeAfterDispose > nativeBefore ? nativeAfterDispose - nativeBefore : 0) / (1024.0 * 1024.0):F3}MiB";
        output.WriteLine(afterLine);
        Console.WriteLine(afterLine);
    }

    private static unsafe string ReadStagedText(StagedSubtitle staged) =>
        staged.WithText((ptr, len) => Encoding.UTF8.GetString(ptr, checked((int)len)));

    private static unsafe (string Name, byte[] Data) ReadStagedFont(StagedSubtitle staged, int index) =>
        staged.WithFont(index, (namePtr, nameLen, dataPtr, dataLen) =>
        {
            var name = nameLen == 0 ? string.Empty : Encoding.UTF8.GetString(namePtr, checked((int)nameLen));
            var data = new byte[checked((int)dataLen)];
            if (data.Length > 0) new ReadOnlySpan<byte>(dataPtr, data.Length).CopyTo(data);
            return (name, data);
        });

    private static SiloClient CreateClient(LoopbackSubtitleServer server)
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

    private static PlaybackPlan CreatePlan(string? fonts = FontsUrl)
    {
        var plan = PlaybackMediaTestSupport.Plan();
        plan.Subtitle = new SubtitleDecision
        {
            Mode = "render",
            TrackId = "file:42:subtitle:3",
            Artifact = new SubtitleArtifact { Url = AssUrl, Format = "ass", MimeType = "text/x-ssa", TimingOriginSeconds = 0 },
            Inventory = [new SubtitleInventoryItem { TrackId = "file:42:subtitle:3", FontBundleUrl = fonts }],
        };
        return plan;
    }

    private sealed class LoopbackSubtitleServer : IDisposable
    {
        private readonly TcpListener _listener;
        private readonly Func<string, Dictionary<string, string>, (int Status, byte[] Body)> _handler;
        private readonly CancellationTokenSource _cts = new();
        private readonly Task _loop;

        public Uri Uri { get; }
        public ConcurrentQueue<(string Path, Dictionary<string, string> Headers)> Requests { get; } = new();

        public LoopbackSubtitleServer(Func<string, Dictionary<string, string>, (int Status, byte[] Body)> handler)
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
                    var (status, body) = _handler(path, headers);
                    var statusText = status switch { 200 => "OK", 401 => "Unauthorized", 404 => "Not Found", _ => "Error" };
                    var responseHead = Encoding.ASCII.GetBytes(
                        $"HTTP/1.1 {status} {statusText}\r\nContent-Type: application/json\r\nContent-Length: {body.Length}\r\nConnection: close\r\n\r\n");
                    try
                    {
                        await stream.WriteAsync(responseHead, _cts.Token).ConfigureAwait(false);
                        if (body.Length > 0) await stream.WriteAsync(body, _cts.Token).ConfigureAwait(false);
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
