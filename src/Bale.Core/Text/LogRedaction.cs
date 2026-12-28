namespace Bale.Core.Text;

/// <summary>What the app's log (Services/Log.cs) says of a failure of the API. What a line may hold is native/bale-core/src/log_redaction.rs's.</summary>
public static class LogRedaction
{
    /// <summary>
    /// The HTTP status of an API failure, which an exception's message lacks: a Silo problem's status and title, and its
    /// detail (server text) only when <paramref name="includeDetail"/>; a bare API failure's status; else empty.
    /// </summary>
    public static string Describe(Exception error, bool includeDetail) => error switch
    {
        Problem problem => includeDetail
            ? $"HTTP {problem.ResponseStatusCode} {problem.Title}: {problem.Detail} "
            : $"HTTP {problem.ResponseStatusCode} {problem.Title} ",
        ApiException api => $"HTTP {api.ResponseStatusCode} ",
        _ => string.Empty,
    };
}
