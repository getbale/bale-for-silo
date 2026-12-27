using Bale.Core.Playback;
using Bale.Xbox.Services;
using FFmpegInteropX;

namespace Bale.Xbox;

/// <summary>
/// Closed captions that are in the video itself (docs/closed-captions.md): each mount's source hands the video's packets to a
/// decoder of the player's subtitles (<see cref="PlayerSubtitles"/>), and the subtitle menu gets a row for each channel that
/// was found. What a pick does to the captions is decided in Rust; here the server is asked for what it takes.
/// </summary>
public sealed partial class PlayerPage
{
    /// <summary>
    /// As the mount's source is configured. <paramref name="config"/> is null for Windows' own source, which hands over no
    /// packets: its plan still decides whether captions stay on.
    /// </summary>
    private void StartCaptions(Mount media, MediaSourceConfig? config)
    {
        try
        {
            var token = _subtitles.OpenCaptions(media.Number, config is null ? null : media.Route.VideoCodec, SubtitleNow());
            if (config is not null) FfmpegSource.ApplyCaptionSink(config, token);
        }
        catch (Exception ex) { LogFailure("closed captions", ex); }
    }

    /// <summary>A subtitle row of the control bar's menu or the Options panel: Off, one of the server's or closed captions.</summary>
    private async Task PickSubtitleAsync(int index)
    {
        var attempt = _attempt;
        switch (_subtitles.Pick(index, SubtitleNow()))
        {
            case SubtitlePick.AskServer:
                await ChangeTracksAsync(null, index);
                break;
            case SubtitlePick.AskServerCaptionsOff:
                UpdateTrackValues();
                await ChangeTracksAsync(null, index);
                break;
            case SubtitlePick.CaptionsOn:
                UpdateTrackValues();
                break;
            case SubtitlePick.TurnOffServers:
                // A step of the pick, not the viewer's own Off: nothing is remembered.
                await ChangeTracksAsync(null, -1, remember: false);
                if (ReferenceEquals(_attempt, attempt)) _subtitles.SettlePick();
                UpdateTrackValues();
                break;
        }
    }

#if DEBUG_SERVER
    /// <summary>The where line's Captions: the channels the play offers and the one picked, and the mount's decoder and its counters.</summary>
    internal string DebugCaptions => _attempt is not { } attempt ? "offered=no picked=no decoder=none (no mount)"
        : _subtitles.DebugCaptions(attempt.Media is not { } media ? null
            : $"route={(media.Route.UseFfmpeg ? "ffmpeg" : "windows")} codec={media.Route.VideoCodec ?? "unknown"}");

    /// <summary>
    /// bale-debug.sh captions cc|cc1..cc4|off: the subtitle menu's CC row of that channel (cc is CC1, the row a stream with CC1
    /// alone lists as "CC") or its Off row, through the menu's own path (Off also turns a server subtitle off, and on a Silo
    /// session saves Off as the viewer's pick, as the row does).
    /// </summary>
    internal async Task<(string Status, string Body)> DebugPickCaptionsAsync(string action)
    {
        if (_attempt is not { Media: { Opened: true, FailureQueued: false } media } attempt || !IsCurrent(attempt, media))
            return ("409 Conflict", "no active player pipeline\n");
        var channel = DebugCaptionChannel(action);
        if (channel is { } wanted && (_subtitles.Captions.Found & (1u << (int)(wanted - 1))) == 0)
            return ("409 Conflict", $"no closed captions found on cc{wanted} of this playback yet\nCaptions: " + DebugCaptions + "\n");
        await PickSubtitleAsync(channel is { } row ? PlaybackClosedCaptions.TrackIndexOf(row) : -1);
        return ("200 OK", "Captions: " + DebugCaptions + "\n");
    }

    /// <summary>The channel a debug action picks: cc and cc1 are CC1, cc2..cc4 the others; null for off.</summary>
    private static uint? DebugCaptionChannel(string action) => action switch
    {
        "cc" or "cc1" => 1u,
        "cc2" => 2u,
        "cc3" => 3u,
        "cc4" => 4u,
        _ => null,
    };
#endif
}
