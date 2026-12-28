#if DEBUG_SERVER
using Bale.Core.Native;
using Bale.Xbox.Services;

namespace Bale.Xbox;

/// <summary>
/// HLS through the optional huitzil_packet_source.dll (bale-debug.sh packet-source on, PacketSourceLibrary): the library reads the
/// playlist and segments through Bale's network functions and FFmpegInteropX takes its packets. Whatever goes wrong while
/// opening falls back to Bale's own HLS reader (native/bale-native/src/film), and the attempt stays on it.
/// </summary>
public sealed partial class PlayerPage
{
    /// <summary>
    /// How far before its target an attempt's first mount may start (owner, 2026-12-20): up to 6 s saves the segment in
    /// between. A seek, skip or reconnect lands as exactly as it can.
    /// </summary>
    private const double PacketSourceResumeToleranceSeconds = 6;

    /// <summary>Has the library hand over this HLS mount's packets, if it is wanted and there.</summary>
    private static async Task<FilmStart> ThroughPacketSourceAsync(Attempt attempt, Mount media, FilmStart start)
    {
        if (!media.Transport.IsHls || !attempt.PacketSource || attempt.PacketSourceRefused) return start;
        var api = await Task.Run(() => PacketSourceLibrary.Api);
        media.Token.ThrowIfCancellationRequested();
        if (api == 0)
        {
            Log.Info($"player: packet source unavailable ({PacketSourceLibrary.Detail})");
            attempt.PacketSourceRefused = true;
            return start;
        }
        var tolerance = attempt.PacketSourceMounted ? 0 : PacketSourceResumeToleranceSeconds;
        attempt.PacketSourceMounted = true;
        return start with { Packets = api, Tolerance = tolerance };
    }
}
#endif
