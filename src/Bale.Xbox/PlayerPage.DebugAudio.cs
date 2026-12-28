#if DEBUG_SERVER
using System.Globalization;
using System.Text;
using Bale.Core.Detail;

namespace Bale.Xbox;

/// <summary>
/// bale-debug.sh audio-track: the Audio menu's pick of a track by its ordinal (audio_tracks position), through the menu's
/// own path (ChangeTracksAsync: a local, fed, reopened or replanned switch), for scripted switches at exact positions. UI thread.
/// </summary>
public sealed partial class PlayerPage
{
    /// <summary>How the last debug-requested change ended: local, feed, reopened or replanned; null = nothing switched.</summary>
    private string? _debugTrackOutcome;

    private static string DebugAudioTrackLine(int ordinal, PlayedAudioTrack track) =>
        string.Create(CultureInfo.InvariantCulture,
            $"{ordinal} {(string.IsNullOrWhiteSpace(track.Language) ? "und" : track.Language)} {track.Codec ?? "?"} {track.Channels?.ToString(CultureInfo.InvariantCulture) ?? "?"}");

    private PlayedAudioTrack[]? DebugAudioCatalog(out int? current)
    {
        current = null;
        if (PlayingSelection() is not { } selection) return null;
        current = selection.AudioIndex;
        return _attempt?.PlayingFile?.AudioTracks ?? [];
    }

    internal string? DebugAudioTracks
    {
        get
        {
            if (DebugAudioCatalog(out var current) is not { } tracks) return null;
            var builder = new StringBuilder();
            for (var i = 0; i < tracks.Length; i++)
                builder.Append(DebugAudioTrackLine(i, tracks[i])).Append(i == current ? " current" : string.Empty).Append('\n');
            return builder.Length == 0 ? "no audio tracks\n" : builder.ToString();
        }
    }

    internal async Task<(string Status, string Body)> DebugPickAudioAsync(int ordinal)
    {
        if (DebugAudioCatalog(out var current) is not { } tracks) return ("409 Conflict", "no active playback\n");
        if (ordinal < 0 || ordinal >= tracks.Length)
            return ("400 Bad Request", $"ordinal out of range (0..{tracks.Length - 1})\n");
        _debugTrackOutcome = null;
        // What a pick from the Options shelf calls (PlayerPage.Face.cs).
        await ChangeTracksAsync(ordinal, null);
        // A pick of the track that plays switches nothing (ChangeTracksAsync saves it as the viewer's choice).
        var outcome = _debugTrackOutcome ?? (ordinal == current ? "unchanged" : "refused");
        _debugTrackOutcome = null;
        return ("200 OK", DebugAudioTrackLine(ordinal, tracks[ordinal]) + " " + outcome + "\n");
    }
}
#endif
