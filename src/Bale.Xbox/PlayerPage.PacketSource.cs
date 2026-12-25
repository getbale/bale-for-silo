#if DEBUG_SERVER
using System.Globalization;
using Bale.Core.Playback;
using Bale.Xbox.Services;
using FFmpegInteropX;
using Windows.Storage.Streams;

namespace Bale.Xbox;

/// <summary>
/// HLS through the optional huitzil_packet_source.dll (bale-debug.sh packet-source on, PacketSourceLibrary): the library reads the
/// playlist and segments through Bale's network functions and FFmpegInteropX takes its packets. Whatever goes wrong while
/// opening falls back to Bale's own HLS reader, and the attempt stays on it.
/// </summary>
public sealed partial class PlayerPage
{
    /// <summary>
    /// How far before its target an attempt's first mount may start (owner, 2026-12-20): up to 6 s saves the segment in
    /// between. A seek, skip or reconnect lands as exactly as it can.
    /// </summary>
    private const double PacketSourceResumeToleranceSeconds = 6;

    /// <summary>
    /// Opens this HLS mount through the packet source and starts its clock where that landed. False: use Bale's own
    /// reader. A mount past the media's end returns true with <see cref="MediaProgressiveStream.EndedWithoutMedia"/>.
    /// </summary>
    private static async Task<bool> TryOpenPacketSourceAsync(Attempt attempt, Mount media, PlaybackMedia transport, double playerStart)
    {
        if (!attempt.PacketSource || attempt.PacketSourceRefused) return false;
        var api = await Task.Run(() => PacketSourceLibrary.Api);
        media.Token.ThrowIfCancellationRequested();
        if (api == 0)
        {
            Log.Info($"player: packet source unavailable ({PacketSourceLibrary.Detail})");
            attempt.PacketSourceRefused = true;
            return false;
        }
        var tolerance = attempt.PacketSourceMounted ? 0 : PacketSourceResumeToleranceSeconds;
        attempt.PacketSourceMounted = true;
        try
        {
            var started = Environment.TickCount64;
            var source = await OpenStepAsync(transport.OpenPacketSourceAsync(api, playerStart, tolerance, media.Token), media.Token);
            media.Progressive = source;
            if (source.EndedWithoutMedia) return true;
            transport.StartPlayerClockAt(source.ListPositionSeconds);
            // FFmpegInteropX wants a stream to open; with a packet source it never reads it.
            media.RandomStream = new InMemoryRandomAccessStream();
            Log.Info(string.Create(CultureInfo.InvariantCulture,
                $"player: packet source open ms={Environment.TickCount64 - started} target={playerStart:0.###} tolerance={tolerance:0} position={source.ListPositionSeconds:0.###} landed={source.LandedSeconds:0.###}"));
            return true;
        }
        catch (Exception ex) when (!media.Token.IsCancellationRequested)
        {
            LogFailure("packet source open", ex);
            attempt.PacketSourceRefused = true;
            return false;
        }
    }

    /// <summary>The two addresses FFmpegInteropX takes the packets from (both or neither). Never log them.</summary>
    private static void ApplyPacketSource(MediaSourceConfig config, PacketSourceStream source)
    {
        config.FFmpegOptions["bale_packet_source_api"] = ((ulong)PacketSourceLibrary.Api).ToString(CultureInfo.InvariantCulture);
        config.FFmpegOptions["bale_packet_source"] = ((ulong)source.Source).ToString(CultureInfo.InvariantCulture);
    }
}
#endif
