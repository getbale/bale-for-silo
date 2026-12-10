using Bale.Core.Api.Models;
using Bale.Core.Detail;
using Microsoft.Kiota.Abstractions;

namespace Bale.Core.Playback;

/// <summary>Which request learned about the session.</summary>
public enum PlaybackSessionLossSource
{
    /// <summary>A progress post (the reporter's heartbeat or a flush).</summary>
    Progress,

    /// <summary>A replan (failure recovery, seek reanchor, track or quality change).</summary>
    Replan,

    /// <summary>A media request (range, segment or playlist). It may come from a proxy or carry only the stream token.</summary>
    Media,
}

/// <summary>What the player does about a failure.</summary>
public enum PlaybackSessionLossAction
{
    /// <summary>Not a lost session: the existing handling applies.</summary>
    None,

    /// <summary>The server lost the session: start a new one from the current position.</summary>
    Renew,

    /// <summary>A media 404/410 that might mean a lost session: confirm with a progress post or replan before renewing.</summary>
    Confirm,
}

/// <summary>
/// The server lost a playback session it did not end on purpose (idle expiry, restart, eviction; silo-server 60ee5122): a
/// progress post, replan or media request then answers 404 <c>playback_session_not_found</c> (or v2 <c>not_found</c>).
/// Android renews it from the current position (PlaybackSessionLifecycle.kt isPlaybackSessionMissing, 64b73d366),
/// checked before counting failed progress ticks. An administrator's end or the paused timeout answers 410 instead
/// (<see cref="PlaybackServerEnds"/>) and is never renewed. An empty-code 404 (a proxy's) does not count.
/// </summary>
public static class PlaybackSessionLoss
{
    public const string NotFoundCode = "playback_session_not_found";
    public const string GenericNotFoundCode = "not_found";

    // silo-server apiv2/problem.go ProblemTypeOrigin; the type's final segment is the problem code.
    private const string ProblemTypeOrigin = "https://siloserver.org/docs/api/v2/problems/";

    /// <summary>A 404 problem whose code says the server has no such session.</summary>
    public static bool IsLost(Exception? error) =>
        error is Problem { ResponseStatusCode: 404 } problem && IsLostCode(problem.Type);

    internal static bool IsLostCode(string? type)
    {
        if (type?.StartsWith(ProblemTypeOrigin, StringComparison.Ordinal) != true) return false;
        var code = type[ProblemTypeOrigin.Length..];
        return code is NotFoundCode or GenericNotFoundCode;
    }

    /// <summary>
    /// The decision for an API failure. A server end (410) is never a loss: <see cref="PlaybackServerEnds"/> handles it first.
    /// </summary>
    public static PlaybackSessionLossAction Decide(PlaybackSessionLossSource source, Exception? error)
    {
        if (PlaybackServerEnds.From(error) is not null) return PlaybackSessionLossAction.None;
        if (source == PlaybackSessionLossSource.Media)
            return error is ApiException { ResponseStatusCode: 404 or 410 } ? PlaybackSessionLossAction.Confirm : PlaybackSessionLossAction.None;
        return IsLost(error) ? PlaybackSessionLossAction.Renew : PlaybackSessionLossAction.None;
    }

    /// <summary>
    /// The decision for a media request's HTTP status: a 404/410 may come from a proxy or an <c>st</c>-only request, so it
    /// only asks for confirmation (a progress post or replan); it never renews on its own.
    /// </summary>
    public static PlaybackSessionLossAction DecideMedia(int status) =>
        status is 404 or 410 ? PlaybackSessionLossAction.Confirm : PlaybackSessionLossAction.None;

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
