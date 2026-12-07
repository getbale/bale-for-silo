using Bale.Core.Playback;
using Bale.Core.Api.Models;

namespace Bale.Core.Tests.Reference;

/// <summary>
/// The plan's two clocks, from android-shared/.../common/player/seek/PlaybackTimelineSeekPolicy.kt.
/// The engine plays "player" time; progress, resume and duration are always "source" (movie) time.
/// A reanchored HLS stream may start its player clock at 0 for a non-zero source position.
/// </summary>
internal sealed record PlaybackTimelineReference(double SourceStartSeconds, double PlayerStartSeconds, double TimelineOffsetSeconds)
{
    public static PlaybackTimelineReference From(TimelineV3? timeline) => new(
        Finite(timeline?.SourceStartSeconds), Finite(timeline?.PlayerStartSeconds), Finite(timeline?.TimelineOffsetSeconds, allowNegative: true));

    /// <summary>sourcePositionForPlayer.</summary>
    public double? SourceForPlayer(double playerSeconds) => Map(playerSeconds, TimelineOffsetSeconds);

    /// <summary>playerPositionForSource.</summary>
    public double? PlayerForSource(double sourceSeconds) => Map(sourceSeconds, -TimelineOffsetSeconds);

    /// <summary>
    /// TvVideoPlaybackStarter.kt: the player mounts at the server's player_start_seconds; only Start
    /// Over's explicit zero overrides that server-defined coordinate.
    /// </summary>
    public double PlayerStart(double? overridePosition) => PlaybackStartPositionReference.Resolve(
        PlaybackStartPositionReference.IsExplicitStartOver(overridePosition) ? overridePosition : null, PlayerStartSeconds, null);

    /// <summary>resolveTvSourceStartPosition: what the reporter attaches as the session's start.</summary>
    public double SourceStart(double? startRequestPosition, double? overridePosition) =>
        PlaybackStartPositionReference.Resolve(startRequestPosition, SourceStartSeconds, PlayerStart(overridePosition));

    /// <summary>
    /// A mount whose player clock starts at <paramref name="playerSeconds"/> of this timeline reads 0
    /// there: the HLS-through-FFmpeg mount starts at a segment boundary, and FFmpeg's clock at 0.
    /// </summary>
    public PlaybackTimelineReference StartingAt(double playerSeconds) =>
        double.IsFinite(playerSeconds) && playerSeconds > 0 ? this with { TimelineOffsetSeconds = TimelineOffsetSeconds + playerSeconds } : this;

    private static double? Map(double position, double offset)
    {
        if (!double.IsFinite(position) || position < 0 || !double.IsFinite(offset)) return null;
        var mapped = position + offset;
        return double.IsFinite(mapped) && mapped >= 0 ? mapped : null;
    }

    private static double Finite(double? value, bool allowNegative = false) =>
        value is { } v && double.IsFinite(v) && (allowNegative || v >= 0) ? v : 0;
}
