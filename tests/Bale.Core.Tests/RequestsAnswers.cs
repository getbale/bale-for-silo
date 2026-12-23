using System.Text.Json.Nodes;

namespace Bale.Core.Tests;

/// <summary>
/// The Requests part of a Silo server. It says what a test sets: nothing the viewer sends changes that by itself. Change it
/// only between two calls, because the server answers on threads of its own.
/// </summary>
internal sealed class RequestsAnswers
{
    public const string Enabled =
        """{"requests_enabled":true,"allowed":true,"state":"available","follow_supported":true,"remove_failed_supported":true}""";

    public const string Refresh = "/api/v2/auth/refresh";

    /// <summary>The only access token that counts; null: any does. A renewed login has the token "new".</summary>
    public string? Login { get; set; }

    public (int Status, string Json) Features { get; set; } = (200, Enabled);

    /// <summary>The viewer's own requests, <see cref="PageSize"/> a page.</summary>
    public JsonObject[] Mine { get; set; } = [];

    public int PageSize { get; set; } = 50;

    /// <summary>What reading the own requests gives instead of them.</summary>
    public (int Status, string Json)? MineInstead { get; set; }

    public (int Status, string Json) Discover { get; set; } = (200, """{"items":[],"row_order":[]}""");

    /// <summary>By "type/id" as the request's path has it.</summary>
    public Dictionary<string, (int Status, string Json)> Titles { get; } = new();

    /// <summary>What every request that changes something is answered with.</summary>
    public (int Status, string Json) Change { get; set; } = (500, "");

    /// <summary>The content type of that answer; null: JSON.</summary>
    public string? ChangeType { get; set; }

    /// <summary>Whether the connection ends instead of answering a request that changes something.</summary>
    public bool DropsChanges { get; set; }

    public LoopbackApiServer Serve() => new(Answer)
    {
        Drops = request => DropsChanges && request.Method != "GET",
        Type = request => request.Method == "GET" ? null : ChangeType,
    };

    public (int Status, string Json)? Answer(LoopbackApiRequest request) => request.Path switch
    {
        Refresh => (200, """{"access_token":"new","refresh_token":"next","expires_in":3600}"""),
        _ when Login is { } login && request.Bearer != login => (401, "{}"),
        _ when request.Method != "GET" => Change,
        "/api/v2/requests/status" => Features,
        "/api/v2/requests/discover" => Discover,
        "/api/v2/requests/mine" => MineInstead ?? MinePage(request.Query.GetValueOrDefault("cursor")),
        var path when path.StartsWith("/api/v2/requests/detail/", StringComparison.Ordinal) =>
            Titles.GetValueOrDefault(path["/api/v2/requests/detail/".Length..], (404, """{"type":"urn:silo:problem:not_found","status":404}""")),
        _ => (404, "{}"),
    };

    /// <summary>A page of the own requests; its cursor is the place of its first one.</summary>
    private (int, string) MinePage(string? cursor)
    {
        var start = cursor is null ? 0 : int.Parse(cursor);
        var next = start + PageSize;
        var page = new JsonObject
        {
            ["items"] = new JsonArray(Mine.Skip(start).Take(PageSize).Select(request => request.DeepClone()).ToArray()),
            ["page"] = new JsonObject { ["has_more"] = next < Mine.Length, ["next_cursor"] = next < Mine.Length ? next.ToString() : null },
        };
        return (200, page.ToJsonString());
    }
}
