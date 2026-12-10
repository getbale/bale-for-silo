#if DEBUG_SERVER
using System.Runtime.InteropServices;
using System.Text;
using Windows.Media.Core;
using Windows.Media.Playback;

namespace Bale.Xbox.Services;

/// <summary>
/// One-off DTS question (debug only): can the console's own Media Foundation decode DTS to PCM? bale_gpu lists the
/// audio decoder MFTs (per DTS subtype and all) and pushes a raw DTS core file through any DTS decoder found; then
/// each clip URL is opened through the system pipeline (MediaSource + MediaPlaybackItem + a muted MediaPlayer, not
/// FFmpegInteropX) and played for about 3 s. Never touches the real player page.
/// </summary>
internal static class DebugDtsProbe
{
    internal const string Usage = "usage: GET /dts-probe?core=<http url of a raw .dts core file>&clips=<url1>,<url2> (core and/or clips; clips comma-separated, at most 8)\n";
    private const int ReportCapacity = 256 * 1024;
    private const int MaxCoreBytes = 32 * 1024 * 1024;
    private static int _busy;

    [DllImport("bale_gpu.dll", ExactSpelling = true)]
    private static extern unsafe uint bale_gpu_dts_probe(byte* dtsCore, uint length, byte* report, uint reportCapacity);

    internal static bool TryParse(string? core, string? clips, out Uri? coreUri, out List<Uri> clipUris, out string error)
    {
        coreUri = null;
        clipUris = [];
        error = Usage;
        if (string.IsNullOrWhiteSpace(core) && string.IsNullOrWhiteSpace(clips)) return false;
        if (!string.IsNullOrWhiteSpace(core))
        {
            if (!TryHttp(core, out var parsed)) return false;
            coreUri = parsed;
        }
        foreach (var part in (clips ?? string.Empty).Split(',', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries))
        {
            if (!TryHttp(part, out var parsed)) return false;
            clipUris.Add(parsed);
        }
        if (clipUris.Count > 8) return false;
        error = string.Empty;
        return true;
    }

    private static bool TryHttp(string text, out Uri uri) =>
        Uri.TryCreate(text, UriKind.Absolute, out uri!) && (uri.Scheme == Uri.UriSchemeHttp || uri.Scheme == Uri.UriSchemeHttps);

    internal static async Task<(string Status, string Body)> RunAsync(string? core, string? clips)
    {
        if (!TryParse(core, clips, out var coreUri, out var clipUris, out var error)) return ("400 Bad Request", error);
        if (Interlocked.CompareExchange(ref _busy, 1, 0) != 0) return ("409 Conflict", "a DTS probe is already running\n");
        try
        {
            var builder = new StringBuilder();
            if (coreUri is not null)
            {
                var data = await DownloadAsync(coreUri, builder);
                if (data is not null)
                {
                    Log.Info("Debug dts-probe: before bale_gpu_dts_probe");
                    // A pool (MTA) thread, never the UI thread.
                    builder.Append(await Task.Run(() => NativeProbe(data)));
                }
            }
            for (var index = 0; index < clipUris.Count; index++)
                builder.Append(await ClipAsync(index, clipUris[index]));
            Log.Info("Debug dts-probe: done");
            return ("200 OK", builder.ToString());
        }
        finally { Interlocked.Exchange(ref _busy, 0); }
    }

    private static async Task<byte[]?> DownloadAsync(Uri uri, StringBuilder builder)
    {
        try
        {
            using var client = new HttpClient { Timeout = TimeSpan.FromSeconds(30) };
            var data = await client.GetByteArrayAsync(uri);
            if (data.Length > MaxCoreBytes)
            {
                builder.Append($"core download: {data.Length} bytes, over the {MaxCoreBytes} byte limit\n");
                return null;
            }
            builder.Append($"core download: {data.Length} bytes\n");
            return data;
        }
        catch (Exception ex)
        {
            builder.Append($"core download: FAILS ({ex.GetType().Name} 0x{unchecked((uint)ex.HResult):X8})\n");
            return null;
        }
    }

    private static unsafe string NativeProbe(byte[] data)
    {
        try
        {
            var buffer = new byte[ReportCapacity];
            uint written;
            fixed (byte* core = data)
            fixed (byte* report = buffer)
                written = bale_gpu_dts_probe(core, (uint)data.Length, report, (uint)buffer.Length);
            return Encoding.UTF8.GetString(buffer, 0, (int)Math.Min(written, (uint)buffer.Length));
        }
        catch (Exception ex)
        {
            // Includes EntryPointNotFoundException for an older bale_gpu.dll.
            return $"DTS probe: FAILS ({ex.GetType().Name} 0x{unchecked((uint)ex.HResult):X8})\n";
        }
    }

    private static string Hr(Exception? ex) => $"0x{unchecked((uint)(ex?.HResult ?? 0)):X8}";

    /// <summary>One clip through the system pipeline: open, audio tracks and their encodings, ~3 s muted play.</summary>
    private static async Task<string> ClipAsync(int index, Uri uri)
    {
        var builder = new StringBuilder($"\n== clip {index + 1}: system MediaSource / MediaPlayer ==\n");
        try
        {
            Log.Info($"Debug dts-probe: clip {index + 1} open");
            using var source = MediaSource.CreateFromUri(uri);
            void OnOpenCompleted(MediaSource sender, MediaSourceOpenOperationCompletedEventArgs args)
            {
                lock (builder)
                    builder.Append(args.Error is null ? "OpenOperationCompleted: ok\n"
                        : $"OpenOperationCompleted: error {Hr(args.Error.ExtendedError)}\n");
            }
            source.OpenOperationCompleted += OnOpenCompleted;
            try
            {
                await source.OpenAsync().AsTask().WaitAsync(TimeSpan.FromSeconds(10));
                lock (builder) builder.Append("OpenAsync: opened\n");
            }
            catch (Exception ex)
            {
                lock (builder) builder.Append($"OpenAsync: FAILS ({ex.GetType().Name} {Hr(ex)})\n");
            }

            var item = new MediaPlaybackItem(source);
            using var player = new MediaPlayer { IsMuted = true, AutoPlay = false };
            var opened = new TaskCompletionSource<bool>(TaskCreationOptions.RunContinuationsAsynchronously);
            void OnOpened(MediaPlayer sender, object args) => opened.TrySetResult(true);
            void OnFailed(MediaPlayer sender, MediaPlayerFailedEventArgs args)
            {
                lock (builder)
                    builder.Append($"MediaFailed: Error={args.Error} ExtendedErrorCode={Hr(args.ExtendedErrorCode)} \"{args.ErrorMessage}\"\n");
                opened.TrySetResult(false);
            }
            player.MediaOpened += OnOpened;
            player.MediaFailed += OnFailed;
            try
            {
                player.Source = item;
                var didOpen = await opened.Task.WaitAsync(TimeSpan.FromSeconds(10));
                lock (builder) builder.Append($"MediaPlayer open: {(didOpen ? "MediaOpened" : "failed")}\n");
                lock (builder) builder.Append(DescribeAudio(item));
                if (didOpen)
                {
                    var session = player.PlaybackSession;
                    var start = session.Position;
                    player.Play();
                    await Task.Delay(TimeSpan.FromSeconds(3));
                    var end = session.Position;
                    lock (builder)
                        builder.Append($"after ~3 s play: state={session.PlaybackState} position {start.TotalSeconds:F2} -> {end.TotalSeconds:F2} s"
                            + $" ({(end > start ? "advances" : "does not advance")})\n");
                    player.Pause();
                }
            }
            catch (TimeoutException)
            {
                lock (builder) builder.Append("MediaPlayer open: timed out after 10 s\n");
                lock (builder) builder.Append(DescribeAudio(item));
            }
            finally
            {
                player.MediaOpened -= OnOpened;
                player.MediaFailed -= OnFailed;
                source.OpenOperationCompleted -= OnOpenCompleted;
                player.Source = null;
            }
        }
        catch (Exception ex)
        {
            lock (builder) builder.Append($"clip: FAILS ({ex.GetType().Name} {Hr(ex)})\n");
        }
        return builder.ToString();
    }

    private static string DescribeAudio(MediaPlaybackItem item)
    {
        try
        {
            var builder = new StringBuilder($"audio tracks: {item.AudioTracks.Count}\n");
            for (var index = 0; index < item.AudioTracks.Count; index++)
            {
                var track = item.AudioTracks[index];
                try
                {
                    var properties = track.GetEncodingProperties();
                    builder.Append($"  track {index}: subtype={properties.Subtype} channels={properties.ChannelCount} rate={properties.SampleRate}"
                        + $" bits={properties.BitsPerSample} bitrate={properties.Bitrate} support={track.SupportInfo.DecoderStatus}/{track.SupportInfo.MediaSourceStatus}\n");
                }
                catch (Exception ex)
                {
                    builder.Append($"  track {index}: encoding properties FAIL ({ex.GetType().Name} {Hr(ex)})\n");
                }
            }
            return builder.ToString();
        }
        catch (Exception ex)
        {
            return $"audio tracks: FAILS ({ex.GetType().Name} {Hr(ex)})\n";
        }
    }
}
#endif
