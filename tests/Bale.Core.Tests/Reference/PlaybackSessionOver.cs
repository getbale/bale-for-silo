using Bale.Core.Playback;

// The C# original, before the Rust port (native/bale-core/src/player_session/ended.rs), for differential tests only.
namespace Bale.Core.Tests.Reference;

/// <summary>Whether a failure says that the play's session is over, read from the server's problem document.</summary>
internal static class PlaybackSessionOver
{
    private const string ProblemTypeOrigin = "https://siloserver.org/docs/api/v2/problems/";

    public static PlaybackServerEnd? End(Exception? error) =>
        error is Problem { ResponseStatusCode: 410, Type: { } type } problem && type.StartsWith(ProblemTypeOrigin, StringComparison.Ordinal)
            ? (type[ProblemTypeOrigin.Length..], problem.Reason) switch
            {
                ("playback_session_paused_timeout", _) => PlaybackServerEnd.PausedTimeout,
                ("playback_session_ended", "admin") => PlaybackServerEnd.Administrator,
                ("playback_session_ended", "no_progress") => PlaybackServerEnd.NoProgress,
                ("playback_session_ended", _) => PlaybackServerEnd.Unspecified,
                _ => null,
            }
            : null;

    public static bool IsLost(Exception? error) =>
        error is Problem { ResponseStatusCode: 404, Type: { } type } && type.StartsWith(ProblemTypeOrigin, StringComparison.Ordinal)
        && type[ProblemTypeOrigin.Length..] is "playback_session_not_found" or "not_found";
}
