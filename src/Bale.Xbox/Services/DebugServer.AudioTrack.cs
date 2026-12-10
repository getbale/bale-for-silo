#if DEBUG_SERVER
using System.Globalization;

namespace Bale.Xbox.Services;

/// <summary>
/// bale-debug.sh audio-track: list the playing file's audio tracks, or pick one by ordinal through the player's Audio menu
/// path (PlayerPage.DebugAudio.cs). Track facts and fixed messages only, never titles.
/// </summary>
internal sealed partial class DebugServer
{
    private const string AudioTrackUsage = "usage: GET /audio-track[?ordinal=<n>]\n";

    private static async Task<(string Status, string Body)> AudioTrackAsync(Dictionary<string, string> query)
    {
        int? ordinal = null;
        if (query.Count > 1 || query.Count == 1 && !query.ContainsKey("ordinal")) return ("400 Bad Request", AudioTrackUsage);
        if (query.TryGetValue("ordinal", out var raw))
        {
            if (!int.TryParse(raw, NumberStyles.None, CultureInfo.InvariantCulture, out var parsed))
                return ("400 Bad Request", AudioTrackUsage);
            ordinal = parsed;
        }
        try
        {
            if (ordinal is not { } wanted)
                return await OnFfmpegUiAsync(() => CurrentPage(out _) is PlayerPage player && player.DebugAudioTracks is { } list
                    ? ("200 OK", list)
                    : ("409 Conflict", "no active player\n"));
            Log.Info($"Debug audio-track: ordinal={wanted}");
            var pick = await OnFfmpegUiAsync(() => CurrentPage(out _) is PlayerPage player
                ? player.DebugPickAudioAsync(wanted)
                : Task.FromResult((Status: "409 Conflict", Body: "no active player\n")));
            var result = await pick;
            Log.Info($"Debug audio-track: {result.Status} {result.Body.TrimEnd()}");
            return result;
        }
        catch (Exception ex)
        {
            var failure = $"debug audio-track failed hr=0x{unchecked((uint)ex.HResult):X8}\n";
            Log.Info(failure.TrimEnd());
            return ("500 Internal Server Error", failure);
        }
    }
}
#endif
