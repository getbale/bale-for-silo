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

    private static string DebugAudioTrackLine(int ordinal, Bale.Core.Api.Models.AudioTrack track) =>
        string.Create(CultureInfo.InvariantCulture,
            $"{ordinal} {(string.IsNullOrWhiteSpace(track.Language) ? "und" : track.Language)} {track.Codec ?? "?"} {track.Channels?.ToString(CultureInfo.InvariantCulture) ?? "?"}");

    private IReadOnlyList<Bale.Core.Api.Models.AudioTrack>? DebugAudioCatalog(out int? current)
    {
        current = null;
        if (PlayingSelection(out var detail) is not { } selection || detail is null) return null;
        current = selection.AudioIndex;
        var version = detail.Versions.FirstOrDefault(version => version.FileId == selection.FileId);
        return (IReadOnlyList<Bale.Core.Api.Models.AudioTrack>?)version?.AudioTracks ?? Array.Empty<Bale.Core.Api.Models.AudioTrack>();
    }

    internal string? DebugAudioTracks
    {
        get
        {
            if (DebugAudioCatalog(out var current) is not { } tracks) return null;
            var builder = new StringBuilder();
            for (var i = 0; i < tracks.Count; i++)
                builder.Append(DebugAudioTrackLine(i, tracks[i])).Append(i == current ? " current" : string.Empty).Append('\n');
            return builder.Length == 0 ? "no audio tracks\n" : builder.ToString();
        }
    }

    internal async Task<(string Status, string Body)> DebugPickAudioAsync(int ordinal)
    {
        if (DebugAudioCatalog(out var current) is not { } tracks) return ("409 Conflict", "no active playback\n");
        if (ordinal < 0 || ordinal >= tracks.Count)
            return ("400 Bad Request", $"ordinal out of range (0..{tracks.Count - 1})\n");
        _debugTrackOutcome = null;
        // The Audio menu's own call (OnTrackChosen).
        await ChangeTracksAsync(ordinal, null);
        // A pick of the track that plays switches nothing (ChangeTracksAsync saves it as the viewer's choice).
        var outcome = _debugTrackOutcome ?? (ordinal == current ? "unchanged" : "refused");
        _debugTrackOutcome = null;
        return ("200 OK", DebugAudioTrackLine(ordinal, tracks[ordinal]) + " " + outcome + "\n");
    }
}
#endif
