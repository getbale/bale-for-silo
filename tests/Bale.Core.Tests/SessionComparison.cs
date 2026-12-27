using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.Json.Serialization;
using Bale.Core.Api.Models;
using Bale.Core.Connection;

namespace Bale.Core.Tests;

/// <summary>What a scenario came to: its result or failure, who is signed in after it, and what the server was asked.</summary>
internal sealed record SessionOutcome(string Result, Exception? Error, string Login, string[] Events, LoopbackApiRequest[] Requests);

/// <summary>Runs one scenario on <see cref="SiloClient"/> and on the class it was, each on a server of its own that answers alike.</summary>
internal static class SessionComparison
{
    public static readonly DateTimeOffset Now = new(2026, 12, 23, 12, 0, 0, TimeSpan.Zero);
    public static readonly ClientIdentity Identity = new("device", "Test Xbox", "xbox", "Bale", "0.2.1", "9032");
    public static readonly TimeProvider Time = new Clock();
    private static readonly JsonSerializerOptions Readable = new() { IncludeFields = true, Converters = { new JsonStringEnumConverter() } };

    private sealed class Clock : TimeProvider
    {
        public override DateTimeOffset GetUtcNow() => Now;
    }

    /// <summary>A client with a login that lasts an hour, and the profile "viewer".</summary>
    /// <param name="today">The class as it was.</param>
    /// <param name="navigate">The app's way to the sign-in page when the session ends.</param>
    public static ISessionClient SignedIn(bool today, Uri server, Func<Task>? navigate = null)
    {
        ISessionClient client = today ? new SessionClientReference(server, Identity, Time, navigate)
            : new SessionClient(server, Identity, Time, navigate);
        client.Restore("old-rt", "old-at", Now.AddHours(1), "viewer", "viewer-proof");
        return client;
    }

    /// <summary>Both come to the same. Gives what the new one came to.</summary>
    public static Task<SessionOutcome> SameAsync(Func<LoopbackApiRequest, LoopbackApiAnswer?> answer, Func<ISessionClient, Task<object?>> scenario) =>
        SameAsync((request, _) => answer(request), scenario);

    /// <param name="answer">Also gets the client, for what happens to it while the server thinks.</param>
    public static async Task<SessionOutcome> SameAsync(Func<LoopbackApiRequest, ISessionClient, LoopbackApiAnswer?> answer,
        Func<ISessionClient, Task<object?>> scenario)
    {
        return AssertSame(await RunAsync(true, answer, scenario), await RunAsync(false, answer, scenario));
    }

    /// <summary>Two runs with the same answers came to the same. Gives the second.</summary>
    public static SessionOutcome AssertSame(SessionOutcome expected, SessionOutcome actual)
    {
        Assert.Equal(string.Join("\n\n", expected.Requests.Select(AsSentNow).Select(Describe)), string.Join("\n\n", actual.Requests.Select(Describe)));
        AssertSameError(expected.Error, actual.Error);
        Assert.Equal(expected.Result, actual.Result);
        Assert.Equal(expected.Login, actual.Login);
        Assert.Equal(expected.Events, actual.Events);
        return actual;
    }

    private static async Task<SessionOutcome> RunAsync(bool today, Func<LoopbackApiRequest, ISessionClient, LoopbackApiAnswer?> answer,
        Func<ISessionClient, Task<object?>> scenario)
    {
        ISessionClient? client = null;
        using var server = LoopbackApiServer.Of(request => Task.FromResult(answer(request, client!)));
        using var _ = client = SignedIn(today, server.Uri);
        object? result = null;
        var error = await Record.ExceptionAsync(async () => result = await scenario(client).WaitAsync(TimeSpan.FromSeconds(30)));
        return new(Text(result), error, Text(client.Login), [.. client.Events], server.Requests);
    }

    /// <summary>All a result says.</summary>
    public static string Text(object? result) => JsonSerializer.Serialize(result, Readable);

    /// <summary>Every status that means something to a client, with every kind of body.</summary>
    /// <param name="document">The body where it is a good one: it fits the calls, and is a problem document as well.</param>
    public static IEnumerable<LoopbackApiAnswer> Answers(string document)
    {
        (string? Type, string Body)[] bodies =
        [
            ("application/json", document), ("application/problem+json; charset=utf-8", document), ("application/json", "{}"), ("application/json", ""),
            (null, ""), (null, document), ("text/html", "<html><title>Sign in</title></html>"), ("application/json", "{\"access_token\":"),
            ("application/json", "[]"), ("application/json", "null"),
        ];
        foreach (var status in new[] { 200, 201, 301, 302, 303, 307, 400, 401, 403, 404, 406, 408, 409, 412, 413, 415, 418, 422, 429, 500, 502, 503, 504 })
        {
            foreach (var (type, body) in bodies) yield return new(status, body, type) { Headers = [("Retry-After", "0")] };
        }
        foreach (var status in new[] { 204, 304 })
        {
            foreach (var type in new[] { null, "text/html" }) yield return new(status, "", type);
        }
    }

    /// <summary>Failures that hold <paramref name="secret"/>: the server's own library repeats what it was sent when it refuses it.</summary>
    public static LoopbackApiAnswer[] FailuresWith(string secret) =>
    [
        .. new[] { 400, 401, 403, 404, 418, 422, 500 }.SelectMany(status => new LoopbackApiAnswer[]
        {
            new(status, $$"""{"title":"Invalid","detail":"Look again","errors":[{"location":"body","value":"{{secret}}"}],"access_token":"{{secret}}"}"""),
            new(status, $$"""{"access_token":"{{secret}}","refresh_token":{{secret}}"""),
            new(status, $"<p>{secret}</p>", "text/html"),
        }),
        new(200, $$"""{"access_token":"{{secret}}","refresh_token":{{secret}}"""), new(200, $"<p>{secret}</p>", "text/html"), LoopbackApiAnswer.Lost,
    ];

    /// <summary>Not in its text, nor in what the server's problem document left in it.</summary>
    public static void AssertShowsNo(string secret, Exception error)
    {
        Assert.DoesNotContain(secret, error.ToString());
        if (error is not Problem problem) return;
        Assert.DoesNotContain(secret, $"{problem.Type} {problem.Title} {problem.Detail}");
        Assert.Null(problem.Errors);
    }

    /// <summary>
    /// The request as it was sent. Not its host, which is another port, nor how its JSON is written, and so its length: the
    /// generated client escapes more of it.
    /// </summary>
    private static string Describe(LoopbackApiRequest request)
    {
        var json = request.Body.StartsWith('{') ? WithoutNewIds(JsonNode.Parse(request.Body)!.AsObject()).ToJsonString() : null;
        var headers = request.Headers.Select(header => (Name: header.Key.ToLowerInvariant(), header.Value))
            .Where(header => header.Name != "host" && (json is null || header.Name != "content-length"))
            .Select(header => $"{header.Name}: {header.Value}").Order(StringComparer.Ordinal);
        return $"{request.Method} {request.Target}\n{string.Join('\n', headers)}\n{json ?? request.Body}";
    }

    /// <summary>Two ids of a plan's summary are made up for each.</summary>
    private static JsonObject WithoutNewIds(JsonObject body)
    {
        if (body.ContainsKey("event_id")) (body["event_id"], body["plan_attempt_id"]) = ("event", "plan-attempt");
        return body;
    }

    /// <summary>
    /// A request of the generated client without two habits that Rust doesn't have: it names app and device once more each time
    /// it repeats a request, and accepts only problem documents where it won't read a good answer.
    /// </summary>
    private static LoopbackApiRequest AsSentNow(LoopbackApiRequest request) => request with
    {
        Headers = request.Headers.ToDictionary(header => header.Key, header => header.Key.ToLowerInvariant() switch
        {
            "accept" when header.Value.StartsWith("application/problem+json", StringComparison.Ordinal) => "application/json",
            var name when name == "x-device-id" || name.StartsWith("x-silo-", StringComparison.Ordinal) => string.Join(", ", header.Value.Split(", ").Distinct()),
            _ => header.Value,
        }),
    };

    /// <summary>
    /// The same failure for whoever handles it. The generated client has two of its own that nobody handles by name: for a
    /// page where JSON belongs, and for a server that stays busy.
    /// </summary>
    private static void AssertSameError(Exception? expected, Exception? actual)
    {
        switch (expected)
        {
            case AggregateException busy:
                var last = Assert.IsAssignableFrom<ApiException>(busy.InnerExceptions[^1]);
                Assert.Equal(last.ResponseStatusCode, Assert.IsAssignableFrom<ApiException>(actual).ResponseStatusCode);
                break;
            case InvalidOperationException { Message: var message } when message.StartsWith("Content type ", StringComparison.Ordinal):
            case JsonException:
                Assert.IsAssignableFrom<JsonException>(actual);
                break;
            case OperationCanceledException:
                Assert.IsAssignableFrom<OperationCanceledException>(actual);
                break;
            case ApiException refused:
                Assert.Equal(refused.ResponseStatusCode, Assert.IsAssignableFrom<ApiException>(actual).ResponseStatusCode);
                Assert.Equal(Words(expected), Words(actual));
                break;
            case HttpRequestException lost:
                Assert.Equal(lost.HttpRequestError, Assert.IsType<HttpRequestException>(actual).HttpRequestError);
                break;
            default:
                Assert.True(expected?.GetType() == actual?.GetType(), $"{expected} is not {actual}");
                Assert.Equal(expected?.Message, actual?.Message);
                break;
        }
    }

    private static (string?, string?, string?) Words(Exception? error) =>
        error is Problem problem ? (problem.Type, problem.Title, problem.Detail) : default;
}
