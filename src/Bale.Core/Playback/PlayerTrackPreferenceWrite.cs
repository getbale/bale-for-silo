using System.Text.Json;
using Bale.Core.Native;

namespace Bale.Core.Playback;

/// <summary>The two series/movie track preferences a pick in the player can change.</summary>
public enum PlayerTrackKind
{
    Audio,
    Subtitle,
}

/// <summary>PUT /api/v2/audio-prefs/{OwnerId} or, for a subtitle, /api/v2/subtitle-prefs/{OwnerId}.</summary>
/// <param name="Body">What it sends, as Rust made it (track_preferences.rs <c>TrackChoice</c>).</param>
public sealed record PlayerTrackPreferenceWrite(string OwnerId, PlayerTrackKind Kind, JsonElement Body);

/// <summary>A pick a plan now plays and the write that remembers it; no write when nothing describes it.</summary>
public sealed record PlayerTrackPlayed(PlayerTrackKind Kind, PlayerTrackPreferenceWrite? Write);

/// <summary>
/// The track preferences players saved for one series or movie, handed to its Detail page underneath (silo-roku 3ae62aa
/// nav.notePlayed tracksSaved), which puts its own picks of those kinds back on Auto and reads its choices again.
/// </summary>
public sealed record PlayerTrackChoiceReturn(string OwnerId, bool Audio, bool Subtitle)
{
    /// <summary><paramref name="pending"/> with <paramref name="write"/> added; a write for another item starts over.</summary>
    public static PlayerTrackChoiceReturn With(PlayerTrackChoiceReturn? pending, PlayerTrackPreferenceWrite write)
    {
        ArgumentNullException.ThrowIfNull(write);
        return BaleCoreTracks.ChoiceReturnWith(pending, write);
    }
}
