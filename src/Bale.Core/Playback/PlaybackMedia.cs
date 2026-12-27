using Bale.Core.Connection;
using Bale.Core.Native;

namespace Bale.Core.Playback;

/// <summary>
/// Authenticated media transport for a captured playback owner. The platform player receives bytes,
/// never bearer credentials or a URL it could fetch without the profile/refresh handler.
/// </summary>
public sealed partial class PlaybackMedia
{
    private readonly Uri _server;
    private readonly PlaybackRequestScope? _scope;
    private readonly IReadOnlyDictionary<string, string> _headers;
    private readonly HeaderCapture? _captureHeaders;

    /// <summary>The client's request headers for a URL and profile, without sending (SiloClient.CaptureHeadersAsync).</summary>
    internal delegate Task<IReadOnlyList<KeyValuePair<string, string>>> HeaderCapture(Uri uri, ProfileRequestOption profile,
        string? rejectedAccessToken, CancellationToken cancellationToken);

    /// <param name="scope">Null for a debug file, which is nobody's.</param>
    internal PlaybackMedia(Uri server, PlaybackRequestScope? scope, PlaybackPlan plan, Uri uri,
        HeaderCapture? captureHeaders = null)
    {
        _captureHeaders = captureHeaders;
        _server = server;
        _scope = scope;
        _headers = plan.Stream?.Headers?
            .Where(header => !header.Key.Equals("Authorization", StringComparison.OrdinalIgnoreCase))
            .ToDictionary(header => header.Key, header => header.Value) ?? [];
        Uri = uri;
        MimeType = plan.Stream?.MimeType;
        Container = plan.Stream?.Container;
        Delivery = plan.Delivery;
        IsHls = string.Equals(plan.Stream?.Protocol, "hls", StringComparison.OrdinalIgnoreCase)
            || Delivery?.EndsWith("_hls", StringComparison.OrdinalIgnoreCase) == true
            || uri.AbsolutePath.EndsWith(".m3u8", StringComparison.OrdinalIgnoreCase);
        IsProgressive = !IsHls && PlaybackProgressive.IsProgressive(plan);
        DurationSeconds = plan.Source?.DurationSeconds;
        Timeline = PlaybackTimeline.From(plan.Timeline);
    }

    public Uri Uri { get; }

    /// <summary>The playback server: HLS children must stay on its media routes.</summary>
    internal Uri Server => _server;

    public string? MimeType { get; }
    public string? Container { get; }
    public string? Delivery { get; }
    public bool IsHls { get; }
    /// <summary>A forward-only server_remux_progressive response: open it with <see cref="OpenNativeProgressiveAsync"/>.</summary>
    public bool IsProgressive { get; }
    public double? DurationSeconds { get; }
    /// <summary>The mount's clocks. An HLS-through-FFmpeg mount shifts it to its first segment (<see cref="StartPlayerClockAt"/>).</summary>
    public PlaybackTimeline Timeline { get; private set; }

    /// <summary>The engine's clock reads 0 at <paramref name="playerSeconds"/> of the plan's player timeline.</summary>
    public void StartPlayerClockAt(double playerSeconds) => Timeline = Timeline.StartingAt(playerSeconds);

    /// <summary>
    /// Every header a media request carries except Range: the client's (bearer token, profile proof,
    /// device) for this media's captured profile, then the plan's stream headers. For the Rust
    /// transport, which sends them itself, and bale-cli. Credentials: never log them. <paramref name="rejectedAccessToken"/>:
    /// the bearer a 401 rejected, refreshed first (once) as for the calls of <see cref="BaleCoreApi"/>.
    /// </summary>
    public async Task<IReadOnlyList<KeyValuePair<string, string>>> NativeHeadersAsync(CancellationToken ct,
        string? rejectedAccessToken = null)
    {
        var capture = _captureHeaders ?? throw new InvalidOperationException("This client cannot hand headers to the native transport.");
        _scope?.Request.CheckCurrent();
#if DEBUG_SERVER
        if (_scope is null) return []; // External debug files never capture or refresh Silo credentials.
#endif
        var client = await capture(Uri, _scope!.Request, rejectedAccessToken, ct).ConfigureAwait(false);
        return client.Concat(_headers).ToArray();
    }

    /// <summary>The seekable original (docs/rust-port.md, slice 7). <paramref name="prefetchBlocks"/>: see <see cref="RustRangeStream.OpenAsync"/>.</summary>
    public Task<RustRangeStream> OpenNativeStreamAsync(CancellationToken ct, int? prefetchBlocks = null, double startSeconds = 0) =>
        RustRangeStream.OpenAsync(this, ct, prefetchBlocks, startSeconds);

    /// <summary>The forward-only remux from its origin (docs/rust-port.md, slice 7 step 5), read ahead on a native thread.</summary>
    public Task<RustProgressiveStream> OpenNativeProgressiveAsync(CancellationToken mountToken)
    {
        if (!IsProgressive) throw new InvalidOperationException("The plan is not a progressive remux.");
        return RustProgressiveStream.OpenAsync(this, mountToken);
    }

    /// <summary>
    /// HLS through FFmpeg (docs/rust-port.md): the Rust reader's forward-only stream from the segment
    /// containing <paramref name="playerStartSeconds"/>; its <see cref="RustProgressiveStream.SegmentStartSeconds"/>
    /// is where the mount's player clock starts.
    /// </summary>
    public Task<RustProgressiveStream> OpenNativeHlsAsync(double playerStartSeconds, CancellationToken mountToken)
    {
        if (!IsHls) throw new InvalidOperationException("The plan is not HLS.");
        return RustProgressiveStream.OpenHlsAsync(this, playerStartSeconds, mountToken);
    }

    /// <summary>Opens the optional packet source for this HLS plan.</summary>
    public Task<PacketSourceStream> OpenPacketSourceAsync(nint api, double startSeconds, double toleranceSeconds, CancellationToken ct)
    {
        if (!IsHls) throw new InvalidOperationException("The plan is not HLS.");
        return PacketSourceStream.OpenAsync(this, api, startSeconds, toleranceSeconds, ct);
    }
}
