namespace Bale.Core;

/// <summary>
/// The server refused a request, or the login ended before one could be sent. A refusal whose answer says why is a
/// <see cref="Problem"/>.
/// </summary>
public class ApiException(string message) : Exception(message)
{
    /// <summary>The answer's HTTP status; 0 when nobody knows it.</summary>
    public int ResponseStatusCode { get; init; }
}

/// <summary>A refusal with the server's problem document (RFC 9457): what a page tells the viewer comes from here.</summary>
public sealed class Problem : ApiException
{
    // .NET's words for an exception that got none, with the name this class had in the generated client: they are only in logs.
    public Problem() : base("Exception of type 'Bale.Core.Api.Models.Problem' was thrown.") { }

    /// <summary>The status as the document repeats it.</summary>
    public long? Status { get; init; }

    /// <summary>An address whose last part names the problem ("…/problems/not_found").</summary>
    public string? Type { get; init; }

    public string? Title { get; init; }

    public string? Detail { get; init; }

    /// <summary>Which of several causes it was, for the few problems that say so (<c>playback_session_ended</c>).</summary>
    public string? Reason { get; init; }

    public IReadOnlyList<ProblemError>? Errors { get; init; }

    /// <summary>
    /// It ends the play's session (native/bale-core/src/player_session/ended.rs): <c>lost</c>, or why the server ended it. Only for what
    /// a player asks.
    /// </summary>
    internal string? SessionOver { get; init; }
}

/// <summary>What is wrong with one field of a request (native/bale-core/src/api.rs, <c>RequestError</c>).</summary>
/// <param name="Location">body.*, query.*, path.* or header.*.</param>
public sealed record ProblemError(string? Location, string? Code);
