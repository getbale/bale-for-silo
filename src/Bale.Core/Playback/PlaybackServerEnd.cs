namespace Bale.Core.Playback;

/// <summary>
/// Why the server ended a playback session for good (PlaybackSessionLifecycle.kt PlaybackServerEnd, Android 56e23561a;
/// Apple 80ae9437, 3e502b4c; Roku 6389fcc). Progress and replans answer it with a 410 problem once the session is over, and
/// only for these ends: any other stop answers 404 (silo-server playback_service.go stoppedAttemptError). Renewing or
/// replanning would undo the stop, so the player leaves with the notice and starts nothing.
/// </summary>
public enum PlaybackServerEnd
{
    /// <summary>
    /// <c>playback_session_ended</c> without a reason, or with one Bale doesn't know: the server may leave it out or add new
    /// ones, so only <c>admin</c> names an administrator.
    /// </summary>
    Unspecified,

    /// <summary><c>playback_session_ended</c>, reason <c>admin</c>: an administrator stopped a player that could not be told directly.</summary>
    Administrator,

    /// <summary>
    /// <c>playback_session_ended</c>, reason <c>no_progress</c>: 30 minutes without media or a forward position (server
    /// 67ad8a0a5).
    /// </summary>
    NoProgress,

    /// <summary>
    /// <c>playback_session_paused_timeout</c>: the session stayed paused past the server's limit
    /// (<c>playback.paused_session_timeout_minutes</c>, 15 by default, server dde5ed2). Only an attempt that advertised
    /// <see cref="PlaybackProtocol.PausedTimeoutFeature"/> gets this answer; others get <see cref="Unspecified"/>'s.
    /// </summary>
    PausedTimeout,
}

public static class PlaybackServerEnds
{
    public const string EndedCode = "playback_session_ended";
    public const string PausedTimeoutCode = "playback_session_paused_timeout";

    /// <summary>The official wording: PlaybackCommandDispatch.kt ADMIN_ENDED_PLAYBACK_NOTICE (player.notice.adminEnded).</summary>
    public const string AdministratorNotice = "An administrator ended this playback session.";

    /// <summary>The official wording: web.player.session.endedNoProgress, which Apple uses too.</summary>
    public const string NoProgressNotice = "Playback stopped because it stalled for too long.";

    /// <summary>The official wording: error.playback_session_ended.</summary>
    public const string UnspecifiedNotice = "This playback session ended. Start playing again.";

    /// <summary>The official wording: player.notice.pausedTimeout (Android, Apple, Roku and the web share the key).</summary>
    public const string PausedTimeoutNotice = "Playback stopped because it was paused for too long.";

    // silo-server apiv2/problem.go ProblemTypeOrigin; the type's final segment is the problem code.
    private const string ProblemTypeOrigin = "https://siloserver.org/docs/api/v2/problems/";

    /// <summary>
    /// Why the server ended the session, or null when this failure does not say it did (ApiResult.playbackServerEnd):
    /// an HTTP 410 problem whose type is one of the two for an ended session.
    /// </summary>
    public static PlaybackServerEnd? From(Exception? error) =>
        error is Problem { ResponseStatusCode: 410, Type: { } type } problem && type.StartsWith(ProblemTypeOrigin, StringComparison.Ordinal)
            ? (type[ProblemTypeOrigin.Length..], problem.Reason) switch
            {
                (PausedTimeoutCode, _) => PlaybackServerEnd.PausedTimeout,
                (EndedCode, "admin") => PlaybackServerEnd.Administrator,
                (EndedCode, "no_progress") => PlaybackServerEnd.NoProgress,
                (EndedCode, _) => PlaybackServerEnd.Unspecified,
                _ => null,
            }
            : null;

    /// <summary>The notice the player leaves with (PlaybackServerEnd.exitNotice).</summary>
    public static string Notice(PlaybackServerEnd end) => end switch
    {
        PlaybackServerEnd.Administrator => AdministratorNotice,
        PlaybackServerEnd.NoProgress => NoProgressNotice,
        PlaybackServerEnd.PausedTimeout => PausedTimeoutNotice,
        _ => UnspecifiedNotice,
    };

    /// <summary>The end that Rust calls so (native/bale-core/src/player_session/ended.rs), by <see cref="LogName"/>.</summary>
    internal static PlaybackServerEnd Named(string name) => name switch
    {
        "administrator" => PlaybackServerEnd.Administrator,
        "no_progress" => PlaybackServerEnd.NoProgress,
        "paused_timeout" => PlaybackServerEnd.PausedTimeout,
        _ => PlaybackServerEnd.Unspecified,
    };

    /// <summary>A fixed log token for the end.</summary>
    public static string LogName(PlaybackServerEnd end) => end switch
    {
        PlaybackServerEnd.Administrator => "administrator",
        PlaybackServerEnd.NoProgress => "no_progress",
        PlaybackServerEnd.PausedTimeout => "paused_timeout",
        _ => "unspecified",
    };
}
