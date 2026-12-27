using Bale.Core.Detail;

namespace Bale.Core.Playback;

/// <summary>Which request learned about the session.</summary>
public enum PlaybackSessionLossSource
{
    /// <summary>A progress post (the reporter's heartbeat or a flush).</summary>
    Progress,

    /// <summary>A replan (failure recovery, seek reanchor, track or quality change).</summary>
    Replan,
}

/// <summary>
/// The server lost a playback session it did not end on purpose (idle expiry, restart, eviction; silo-server 60ee5122): a
/// progress post or a replan then answers 404 (native/bale-core/src/player_session/ended.rs). Android renews it from the
/// current position (PlaybackSessionLifecycle.kt isPlaybackSessionMissing, 64b73d366). An administrator's end or the paused
/// timeout answers 410 instead (<see cref="PlaybackServerEnds"/>) and is never renewed. A media request that fails says nothing
/// by itself: the replan that follows it does.
/// </summary>
public static class PlaybackSessionLoss
{
    internal const string Word = "lost";

    /// <summary>Whether this failure of a player's question says that the server has no such session.</summary>
    public static bool IsLost(Exception? error) => error is Problem { SessionOver: Word };

    /// <summary>
    /// The renewal's choices: the same edition, the file that was playing and the tracks its plan played (an in-player
    /// pick included). A plan without a subtitle means Off.
    /// </summary>
    public static PlaybackSelection RenewalSelection(PlaybackSelection original, string? playingFileId, long? audioIndex,
        long? subtitleIndex)
    {
        ArgumentNullException.ThrowIfNull(original);
        return original with
        {
            FileId = playingFileId ?? original.FileId,
            AudioIndex = audioIndex is >= 0 and <= int.MaxValue ? (int)audioIndex.Value : original.AudioIndex,
            SubtitleIndex = subtitleIndex is >= 0 and <= int.MaxValue ? (int)subtitleIndex.Value : -1,
        };
    }
}

/// <summary>
/// Renews at most once per lost-session event: a session lost again soon after a renewal (inside
/// <see cref="QuietPeriod"/>) is not renewed, so a server that keeps forgetting sessions ends in the ordinary failure
/// instead of a loop.
/// </summary>
public sealed class PlaybackSessionRenewalGate
{
    public static TimeSpan QuietPeriod { get; } = TimeSpan.FromMinutes(2);

    private readonly TimeProvider _time;
    private long? _renewedAt;

    public PlaybackSessionRenewalGate(TimeProvider? time = null) => _time = time ?? TimeProvider.System;

    /// <summary>True (and remembered) when this loss may renew; false right after a renewal.</summary>
    public bool TryRenew()
    {
        var now = _time.GetTimestamp();
        if (_renewedAt is { } at && _time.GetElapsedTime(at, now) < QuietPeriod) return false;
        _renewedAt = now;
        return true;
    }

    /// <summary>A new title or a viewer's retry starts a fresh count.</summary>
    public void Reset() => _renewedAt = null;
}
