using Bale.Core.Native;
using Bale.Core.Api.Models;

namespace Bale.Core.Playback;

/// <summary>
/// The plan's two clocks, from android-shared/.../common/player/seek/PlaybackTimelineSeekPolicy.kt.
/// The engine plays "player" time; progress, resume and duration are always "source" (movie) time.
/// A reanchored HLS stream may start its player clock at 0 for a non-zero source position.
/// </summary>
public sealed record PlaybackTimeline(double SourceStartSeconds, double PlayerStartSeconds, double TimelineOffsetSeconds)
{
    public static PlaybackTimeline From(TimelineV3? timeline) => new(
        Finite(timeline?.SourceStartSeconds), Finite(timeline?.PlayerStartSeconds), Finite(timeline?.TimelineOffsetSeconds, allowNegative: true));

    /// <summary>sourcePositionForPlayer.</summary>
    public double? SourceForPlayer(double playerSeconds) =>
        BaleCorePlaybackSeek.bale_core_seek_map(playerSeconds, TimelineOffsetSeconds, toPlayer: 0).ToNullable();

    /// <summary>playerPositionForSource.</summary>
    public double? PlayerForSource(double sourceSeconds) =>
        BaleCorePlaybackSeek.bale_core_seek_map(sourceSeconds, TimelineOffsetSeconds, toPlayer: 1).ToNullable();

    /// <summary>
    /// TvVideoPlaybackStarter.kt: the player mounts at the server's player_start_seconds; only Start
    /// Over's explicit zero overrides that server-defined coordinate.
    /// </summary>
    public double PlayerStart(double? overridePosition) =>
        BaleCorePlaybackSeek.bale_core_seek_player_start(PlayerStartSeconds, new(overridePosition));

    /// <summary>resolveTvSourceStartPosition: what the reporter attaches as the session's start.</summary>
    public double SourceStart(double? startRequestPosition, double? overridePosition) =>
        BaleCorePlaybackSeek.bale_core_seek_source_start(
            SourceStartSeconds, PlayerStartSeconds, new(startRequestPosition), new(overridePosition));

    /// <summary>
    /// A mount whose player clock starts at <paramref name="playerSeconds"/> of this timeline reads 0
    /// there: the HLS-through-FFmpeg mount starts at a segment boundary, and FFmpeg's clock at 0.
    /// </summary>
    public PlaybackTimeline StartingAt(double playerSeconds) =>
        BaleCorePlaybackSeek.bale_core_seek_starting_at(TimelineOffsetSeconds, playerSeconds).ToNullable() is { } offset
            ? this with { TimelineOffsetSeconds = offset } : this;

    private static double Finite(double? value, bool allowNegative = false) =>
        BaleCorePlaybackSeek.bale_core_seek_finite(new(value), Convert.ToByte(allowNegative));
}
