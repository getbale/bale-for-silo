using Bale.Core.Native;
using Bale.Core.Api.Models;

namespace Bale.Core.Playback;

/// <summary>Absolute source/movie seconds, shared by player skips and the debug seek endpoint.</summary>
public sealed record PlaybackSeek(double Seconds, bool Pause = false)
{
    // silo-android TvPlayerScreen.kt LEGACY_TV_VIDEO_SEEK_INTERVALS and model/settings/SeekIntervals.kt.
    public const int SkipBackSeconds = 10;
    public const int SkipForwardSeconds = 30;

    public double? PlayerPosition(PlaybackTimeline timeline, double? duration)
    {
        // Invalid source requests were rejected before the timeline was accessed.
        if (timeline is null && BaleCorePlaybackSeek.bale_core_seek_valid_request(
                Seconds, new(duration), double.PositiveInfinity) == 0) return null;
        return BaleCorePlaybackSeek.bale_core_seek_player_position(
            Seconds, timeline!.TimelineOffsetSeconds, new(duration), BaleCorePlaybackSeek.TimeSpanLimit).ToNullable();
    }

    public static double SkipTarget(double origin, double? duration, bool forward) =>
        BaleCorePlaybackSeek.bale_core_seek_skip_target(origin, new(duration), Convert.ToByte(forward));

    /// <summary>
    /// PlaybackTimelineSeekPolicy.kt without a player-supplied window override: only the server
    /// may prove an HLS extent. Windows reports a growing EVENT's produced window as seekable,
    /// but seeking even within it can jump to the moving production edge. Reopen that route at
    /// the requested source time; complete VOD plans still use native seeks.
    /// </summary>
    public bool CanSeekInMount(PlaybackPlan plan, bool isHls, bool canSeek) =>
        BaleCorePlaybackSeek.bale_core_seek_can_seek(
            plan is null && !canSeek ? default : new(plan!), Seconds, BaleCorePlaybackSeek.TimeSpanLimit,
            Convert.ToByte(isHls), Convert.ToByte(canSeek)) != 0;
}
