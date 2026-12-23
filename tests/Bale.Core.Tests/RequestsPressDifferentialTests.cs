using System.Text.Json.Nodes;
using Bale.Core.Requests;

namespace Bale.Core.Tests;

/// <summary>
/// What a press of a button on the Requests pages becomes when Rust sends it, against the C# it replaces, for every answer
/// there can be. Above all: how often it is sent.
/// </summary>
public sealed class RequestsPressDifferentialTests
{
    /// <summary>Answers to a press: every status with three kinds of body, and every kind of body with a few statuses.</summary>
    private static IEnumerable<(int Status, string? Type, string Body)> AnswersToAPress()
    {
        const string words = """{"type":"urn:silo:problem:conflict","detail":"Words"}""";
        int[] statuses =
        [
            200, 201, 204, 300, 301, 302, 303, 304, 307, 308, 400, 402, 403, 404, 405, 406, 408, 409, 410, 413, 415, 422, 429, 500, 501, 502,
            503, 504, 520, 524,
        ];
        foreach (var status in statuses)
            foreach (var (type, body) in new[] { (null, ""), (null, words), ("text/html", "<html>") }) yield return (status, type, body);
        string[] bodies =
        [
            "{}", "null", "[]", "7", "oops", """{"detail":""", """{"type":7,"detail":["x"]}""", """{"detail":"Words"}""", """{"type":"","detail":"Words"}""",
            """{"type":" ","title":"T"}""", """{"type":"https://silo/errors/validation_failed","detail":"Words"}""", """{"type":"capability_disabled"}""",
            """{"type":"about:blank","detail":" "}""", """{"id":"r1","media_type":"movie","tmdb_id":1,"status":"pending","outcome":"active"}""",
            """{"id":"r1","media_type":"movie","tmdb_id":0,"status":"pending","outcome":"active"}""", """{"following":true,"state":"pending"}""",
        ];
        foreach (var body in bodies)
            foreach (var status in new[] { 200, 404, 409, 502, 503 }) yield return (status, null, body);
        yield return (409, "application/json; charset=utf-8", words);
        yield return (409, "text/plain", "Words");
    }

    /// <summary>
    /// Whatever a server, or something in front of it, says to a press: the same words, the same buttons afterwards, and one
    /// request.
    /// </summary>
    [Theory]
    [InlineData("create")]
    [InlineData("cancel")]
    [InlineData("remove")]
    [InlineData("follow")]
    [InlineData("unfollow")]
    public async Task APressEndsTheSameWhateverTheAnswer(string button)
    {
        var server = WithSomethingFor(button);
        using var twin = new RequestsTwin(server);
        var differences = new List<string>();
        var isNew = true;
        foreach (var (status, type, body) in AnswersToAPress())
        {
            // A busy server is asked again about following, seconds later.
            if (button.EndsWith("follow", StringComparison.Ordinal) && status is 429 or 503 or 504) continue;
            // The server's description has none for this: the generated client didn't read what it says.
            if (button == "unfollow" && status == 409) continue;
            if (isNew) await OpenAsync(twin);
            isNew = true;
            (server.Change, server.ChangeType) = ((status, body), type);
            var before = twin.Requests.Length;
            var difference = await Record.ExceptionAsync(async () =>
            {
                var result = await PressAsync(twin, button);
                Assert.NotNull(result);
                // Only a plain refusal leaves everything as it was, for the next press.
                isNew = result.Succeeded || result.Unconfirmed;
            });
            if (difference is not null) differences.Add($"{status} {type} {body}: {difference.Message.ReplaceLineEndings(" ")}");
            if (twin.Requests.Length != before + 2) differences.Add($"{status} {type} {body}: {twin.Requests.Length - before} requests");
        }
        Assert.True(differences.Count == 0, string.Join('\n', differences));
    }

    /// <summary>The one case that sends a press again: the server refused the login, so it did nothing.</summary>
    [Theory]
    [InlineData("create")]
    [InlineData("cancel")]
    [InlineData("remove")]
    [InlineData("follow")]
    public async Task APressWithAnOldLoginIsSentAgainWithTheNewOne(string button)
    {
        var server = WithSomethingFor(button);
        using var twin = new RequestsTwin(server);
        await OpenAsync(twin);
        server.Login = "new";
        server.Change = (200, button == "follow" ? """{"following":true,"state":"pending","reason":"already_requested"}"""
            : """{"id":"r1","media_type":"movie","tmdb_id":1,"status":"approved","outcome":"active"}""");
        var before = twin.Requests.Length;
        Assert.True((await PressAsync(twin, button))!.Succeeded);
        var asked = twin.Requests[before..];
        Assert.Equal(["old", null, "new", "old", null, "new"], asked.Select(request => request.Bearer));
        Assert.All([asked[1], asked[4]], request => Assert.Equal(RequestsAnswers.Refresh, request.Path));
    }

    /// <summary>A pending request, a failed one, and a title that the button is for.</summary>
    private static RequestsAnswers WithSomethingFor(string button)
    {
        static JsonObject Own(int id, string state, string outcome) => JsonNode.Parse(
            $$"""{"id":"r{{id}}","media_type":"movie","tmdb_id":{{id}},"title":"T","state":"{{state}}","status":"{{state}}","outcome":"{{outcome}}"}""")!.AsObject();
        var standing = button switch
        {
            "follow" => """{"state":"pending","reason":"already_requested"}""",
            "unfollow" => """{"state":"pending","reason":"already_requested","following":true}""",
            _ => """{"requestable":true}""",
        };
        return new()
        {
            Mine = [Own(1, "pending", "active"), Own(2, "failed", "failed")],
            Titles = { ["movie/3"] = (200, $$"""{"media_type":"movie","tmdb_id":3,"title":"T","request":{{standing}} }""") },
        };
    }

    /// <summary>Another viewer opens the list and the title.</summary>
    private static async Task OpenAsync(RequestsTwin twin)
    {
        twin.Reset();
        await twin.StatusAsync();
        Assert.Null(await twin.LoadAsync());
        Assert.Null(await twin.OpenAsync("movie", 3, force: false));
    }

    private static Task<RequestMutationResult?> PressAsync(RequestsTwin twin, string button) => button switch
    {
        "create" => twin.CreateAsync(),
        "cancel" => twin.TakeOfferAsync(0, 0),
        "remove" => twin.TakeOfferAsync(0, 1),
        _ => twin.FollowAsync(),
    };
}
