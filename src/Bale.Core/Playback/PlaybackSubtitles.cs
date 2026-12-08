using Bale.Core.Api.Models;
using Bale.Core.Native;

namespace Bale.Core.Playback;

/// <summary>
/// What the player needs to draw a plan's subtitle track itself: the sidecar and its font bundle (both
/// header-authenticated API URLs), the overlay's format, and the key under which fetched bytes may
/// be reused by a remount of the same track.
/// </summary>
public sealed record PlaybackSubtitleSource(Uri Uri, uint Format, string Mode, double TimingOriginSeconds, Uri? FontBundle)
{
    /// <summary>Overlay formats: 0–2 load text; Pgs uses the separate binary-window decoder.</summary>
    public const uint Ass = 0, Srt = 1, WebVtt = 2, Pgs = 3;

    public bool IsBitmap => Format == Pgs;

    /// <summary>Fixed name for logs; never server text.</summary>
    public string FormatName => Format switch { Ass => "ass", Srt => "srt", Pgs => "sup", _ => "vtt" };

    /// <summary>Session-scoped URLs: a seek reanchor or recovery mount of the same track keeps the key.</summary>
    public string CacheKey => Uri.AbsoluteUri + "\n" + FontBundle?.AbsoluteUri;
}

/// <summary>
/// An image track (PGS, DVD, DVB) the player draws from the container itself: the AVStream index the
/// FFmpeg demuxer hands to the overlay. There is no sidecar to fetch.
/// </summary>
public sealed record PlaybackEmbeddedSubtitle(int StreamIndex)
{
    /// <summary>The wrapper's bale_subtitle_stream range.</summary>
    public const int MaxStreamIndex = 65535;
}

/// <summary>
/// silo-server SubtitleDecisionV3: "render" and "convert" hand the client an artifact to draw;
/// "off" and "burn_in" need nothing. "render" with an embedded stream and no artifact is an image track
/// in the direct-played container (the original_http native_embedded claim): see ResolveEmbedded.
/// </summary>
public static class PlaybackSubtitleResolver
{
    /// <summary>The in-container image track this plan asks the client to draw, or null.</summary>
    public static PlaybackEmbeddedSubtitle? ResolveEmbedded(PlaybackPlan? plan) =>
        plan is not null && BaleCoreNative.Call("subtitles.resolve_embedded", writer => writer.Server("plan", plan),
            BaleCoreJson.Default.NullableInt64) is { } index ? new((int)index) : null;

    /// <summary>
    /// A direct-played container's embedded PGS track, drawn from the server's lossless .sup windows
    /// (the inventory row's sidecar, the same URL a packaged plan names as its artifact) instead of the
    /// demuxer: after a seek the demuxer starts at a video keyframe and never sees a cue that began
    /// earlier, so it stayed blank until the next display set (owner, 2026-11-16). DVD/DVB images have
    /// no sidecar and stay on the demuxer (ResolveEmbedded).
    /// </summary>
    public static PlaybackSubtitleSource? ResolveEmbeddedPgs(PlaybackPlan? plan, Uri server)
    {
        if (plan?.Subtitle is not { Embedded: not null, Artifact: null, Mode: "render", TrackId: { Length: > 0 } trackId } subtitle
            || ResolveEmbedded(plan) is null
            || subtitle.Inventory?.FirstOrDefault(item => item?.TrackId == trackId) is not { Url: { Length: > 0 } url } row
            || Format(row.Codec, null) != PlaybackSubtitleSource.Pgs
            || PlaybackMediaUrl.ResolveSubtitle(url, server) is not { } uri
            || !uri.AbsolutePath.EndsWith(".sup", StringComparison.Ordinal)) return null;
        // SUP PTS is source time, as for a packaged plan's artifact (timing origin 0).
        return new(uri, PlaybackSubtitleSource.Pgs, "render", 0, null);
    }

    public static PlaybackSubtitleSource? Resolve(PlaybackPlan? plan, Uri server)
    {
        if (plan?.Subtitle is not { Embedded: null, Artifact: { } artifact } subtitle) return null;
        var mode = subtitle.Mode switch { "render" => "render", "convert" => "convert", _ => null };
        if (mode is null || Format(artifact.Format, artifact.MimeType) is not { } format
            || PlaybackMediaUrl.ResolveSubtitle(artifact.Url, server) is not { } uri) return null;

        Uri? fonts = null;
        // Only embedded ASS/SSA carries attachments (subtitle_inventory_v3.go SubtitleFontBundleURLV3).
        // An unusable bundle URL only loses the fonts: libass falls back to system fonts.
        if (format == PlaybackSubtitleSource.Ass && !string.IsNullOrEmpty(subtitle.TrackId)
            && subtitle.Inventory?.FirstOrDefault(item => item?.TrackId == subtitle.TrackId) is { FontBundleUrl: { Length: > 0 } bundle }
            && PlaybackMediaUrl.ResolveSubtitle(bundle, server) is { } resolved
            && resolved.AbsolutePath.EndsWith("/fonts", StringComparison.Ordinal))
            fonts = resolved;

        var origin = artifact.TimingOriginSeconds is { } seconds && double.IsFinite(seconds) ? seconds : 0;
        return new(uri, format, mode, origin, fonts);
    }

    /// <summary>
    /// The declared format wins; the MIME type decides when it is absent or unknown. Implemented in
    /// Rust (native/bale-core/src/subtitles.rs); URL checks stay here with .NET's Uri (PlaybackMediaUrl).
    /// </summary>
    internal static uint? Format(string? format, string? mimeType) =>
        BaleCoreNative.Call("subtitles.format", writer =>
        {
            writer.Text("format", format);
            writer.Text("mime_type", mimeType);
        }, BaleCoreJson.Default.NullableUInt32);
}

public static class PlaybackSubtitleText
{
    /// <summary>Far above any real script; a guard against a runaway response, not a tuning value.</summary>
    public const int MaxBytes = 16 * 1024 * 1024;

    /// <summary>
    /// The overlay parses UTF-8. The server's conversions are UTF-8 already; a stored file served as is
    /// (subrip_sidecar_v1) may still open with a byte-order mark, so strip UTF-8's and transcode UTF-16.
    /// Delegates to Rust (<c>native/bale-core/src/subtitle_stage.rs</c>).
    /// </summary>
    public static byte[] ToUtf8(byte[] data) => BaleCoreSubtitleStage.ToUtf8(data);
}

public sealed record SubtitleFont(string Name, byte[] Data);

/// <summary>Callback that borrows a native byte slice while the owning <see cref="StagedSubtitle"/> handle is pinned.</summary>
public unsafe delegate TResult NativeSliceCallback<out TResult>(byte* data, nuint length);

/// <summary>Callback that borrows a native font's UTF-8 name and raw bytes while the owning handle is pinned.</summary>
public unsafe delegate TResult NativeFontCallback<out TResult>(byte* name, nuint nameLength, byte* data, nuint dataLength);

/// <summary>Borrowed view of a <see cref="StagedSubtitle"/>'s normalized UTF-8 script text.</summary>
public readonly struct StagedSubtitleText
{
    private readonly StagedSubtitle _stage;

    internal StagedSubtitleText(StagedSubtitle stage) => _stage = stage;

    public int Length => _stage.TextLength;

    /// <summary>
    /// Invokes <paramref name="callback"/> with a borrowed pointer to the normalized UTF-8 script bytes
    /// while holding the owning native handle alive.
    /// </summary>
    public unsafe TResult WithText<TResult>(NativeSliceCallback<TResult> callback) => _stage.WithText(callback);
}

/// <summary>
/// A text/ASS subtitle script and its decoded embedded fonts staged in native memory
/// (<c>native/bale-core/src/subtitle_stage.rs</c>). Raw pointers are borrowed directly into
/// <c>bale_gpu</c>'s overlay so font bundles (up to 46 MiB on the wire, 32 MiB decoded) never enter
/// the managed LOH. Dispose when the cached payload is replaced, cleared, or playback stops.
/// </summary>
public sealed class StagedSubtitle : IDisposable
{
    private readonly SubtitleStageHandle _handle;

    internal StagedSubtitle(SubtitleStageHandle handle)
    {
        _handle = handle;
        TextLength = ReadTextLength(handle);
        FontCount = ReadFontCount(handle);
    }

    public int TextLength { get; }
    public int FontCount { get; }
    public StagedSubtitleText Text => new(this);

    /// <summary>
    /// Invokes <paramref name="callback"/> with a borrowed pointer to the normalized UTF-8 script bytes
    /// while holding the native handle alive.
    /// </summary>
    public unsafe TResult WithText<TResult>(NativeSliceCallback<TResult> callback)
    {
        var held = false;
        try
        {
            _handle.DangerousAddRef(ref held);
            if (BaleCoreSubtitleStage.GetText(_handle.DangerousGetHandle(), out var slice) != BaleCoreSubtitleStage.StatusOk)
                throw new ObjectDisposedException(nameof(StagedSubtitle));
            return callback(slice.Ptr, slice.Len);
        }
        finally
        {
            if (held) _handle.DangerousRelease();
        }
    }

    /// <summary>
    /// Invokes <paramref name="callback"/> with borrowed pointers to font <paramref name="index"/>'s
    /// UTF-8 name and decoded font bytes while holding the native handle alive.
    /// </summary>
    public unsafe TResult WithFont<TResult>(int index, NativeFontCallback<TResult> callback)
    {
        ArgumentOutOfRangeException.ThrowIfNegative(index);
        ArgumentOutOfRangeException.ThrowIfGreaterThanOrEqual(index, FontCount);
        var held = false;
        try
        {
            _handle.DangerousAddRef(ref held);
            if (BaleCoreSubtitleStage.GetFont(_handle.DangerousGetHandle(), (uint)index, out var slice) != BaleCoreSubtitleStage.StatusOk)
                throw new ArgumentOutOfRangeException(nameof(index));
            return callback(slice.NamePtr, slice.NameLen, slice.DataPtr, slice.DataLen);
        }
        finally
        {
            if (held) _handle.DangerousRelease();
        }
    }

    public void Dispose() => _handle.Dispose();

    private static int ReadTextLength(SubtitleStageHandle handle)
    {
        var held = false;
        try
        {
            handle.DangerousAddRef(ref held);
            return BaleCoreSubtitleStage.GetText(handle.DangerousGetHandle(), out var slice) == BaleCoreSubtitleStage.StatusOk
                ? checked((int)slice.Len)
                : 0;
        }
        finally
        {
            if (held) handle.DangerousRelease();
        }
    }

    private static int ReadFontCount(SubtitleStageHandle handle)
    {
        var held = false;
        try
        {
            handle.DangerousAddRef(ref held);
            return checked((int)BaleCoreSubtitleStage.GetFontCount(handle.DangerousGetHandle()));
        }
        finally
        {
            if (held) handle.DangerousRelease();
        }
    }
}

/// <summary>
/// A bounded PGS <c>.sup</c> window staged in native memory (<c>native/bale-core/src/subtitle_stage.rs</c>).
/// Raw pointers are borrowed directly into <c>bale_gpu</c>'s PGS decoder so up to 16 MiB windows never
/// enter the managed LOH. Dispose immediately after decoding.
/// </summary>
public sealed class StagedPgsWindow : IDisposable
{
    private readonly SubtitleStageHandle _handle;

    internal StagedPgsWindow(SubtitleStageHandle handle)
    {
        _handle = handle;
        Length = ReadLength(handle);
    }

    public int Length { get; }

    /// <summary>
    /// Invokes <paramref name="callback"/> with a borrowed pointer to the raw binary <c>.sup</c> bytes
    /// while holding the owning native handle alive.
    /// </summary>
    public unsafe TResult WithBytes<TResult>(NativeSliceCallback<TResult> callback)
    {
        var held = false;
        try
        {
            _handle.DangerousAddRef(ref held);
            if (BaleCoreSubtitleStage.GetText(_handle.DangerousGetHandle(), out var slice) != BaleCoreSubtitleStage.StatusOk)
                throw new ObjectDisposedException(nameof(StagedPgsWindow));
            return callback(slice.Ptr, slice.Len);
        }
        finally
        {
            if (held) _handle.DangerousRelease();
        }
    }

    public void Dispose() => _handle.Dispose();

    private static int ReadLength(SubtitleStageHandle handle)
    {
        var held = false;
        try
        {
            handle.DangerousAddRef(ref held);
            return BaleCoreSubtitleStage.GetText(handle.DangerousGetHandle(), out var slice) == BaleCoreSubtitleStage.StatusOk
                ? checked((int)slice.Len)
                : 0;
        }
        finally
        {
            if (held) handle.DangerousRelease();
        }
    }
}

/// <summary>
/// GET /api/v2/stream/{session}/subtitles/{track}/fonts: {"items":[{"name","data"}]} or, from the frozen
/// v1 shape, a bare array; data is base64. The server stops at 32 fonts / 32 MiB; the same caps apply
/// here so a misbehaving response cannot exhaust the console's memory.
/// Delegates to Rust (<c>native/bale-core/src/subtitle_stage.rs</c>).
/// </summary>
public static class SubtitleFontBundle
{
    public const int MaxFonts = 32;
    public const int MaxTotalBytes = 32 * 1024 * 1024;
    // 32 MiB as base64 plus names and JSON syntax.
    public const int MaxResponseBytes = 46 * 1024 * 1024;

    /// <summary>Entries with missing, empty or invalid data are skipped; malformed JSON throws.</summary>
    public static IReadOnlyList<SubtitleFont> Parse(ReadOnlySpan<byte> json) =>
        BaleCoreSubtitleStage.ParseFontBundle(json);
}
