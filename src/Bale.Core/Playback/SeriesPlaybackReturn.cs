namespace Bale.Core.Playback;

/// <summary>
/// The episode that the series page selects when the player closes, as Rust gives it (native/bale-app/src/player_face/up_next.rs).
/// </summary>
public sealed record SeriesPlaybackReturn(string SeriesId, string EpisodeId, long? SeasonNumber)
{
    /// <summary>The finished episode's number, when the player did not know the next one yet.</summary>
    public long? UnresolvedFinishedEpisodeNumber { get; init; }
}
