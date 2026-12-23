using System.Text.Json;
using Bale.Core.Browse;
using Microsoft.Kiota.Abstractions;

namespace Bale.Core.Tests;

/// <summary>
/// The badges on cards, the library tabs and a dismissal from Home, read and written in Rust, against the C# they were: the
/// same requests and the same made of every answer. Their callers only log a failure, so what it says isn't compared.
/// </summary>
public sealed class MenuCallsTests
{
    private const string OverlayConfig = "/api/v2/settings/overlay-config";
    private const string ChosenOverlays = "/api/v2/settings/values/effective";
    private const string Libraries = "/api/v2/user/libraries";

    /// <summary>Fits every call, a renewed login's included, and is a problem document as well.</summary>
    private const string Document = """
        {"type":"about:blank","title":"Not found","detail":"Look again","status":404,
         "access_token":"new-at","refresh_token":"new-rt","expires_in":3600,
         "enabled":true,"defaults":{"version":2,"preset":"pill","items":{"year":{"enabled":true,"position":"bottom_left"}}},
         "images":[{"ref":"0123456789abcdef0123456789abcdef","width":64,"height":32}],
         "items":[{"key":"ui.card_overlays","value":{"version":2,"preset":"band","style":{"size":1.25},"items":{"resolution":{"enabled":true}}}},
                  {"id":"b","name":"B","type":"movies","sort_order":2},{"id":"a","name":"A","type":"Series","sort_order":1},
                  {"id":"m","name":"M","type":"mixed"},{"id":"n","name":"N","type":"music","sort_order":2},{"id":"o","type":"audiobooks"}]}
        """;

    private static readonly MediaCard Card =
        new("e/1 é", "episode", "Title", null, null, null, null, null, null, null, null, null, "s \"<é>\"", [], null, null, null);

    /// <summary>How a call failed: ended by its caller, refused with a status, without an answer, or with one that can't be read.</summary>
    private static string Failure(Exception error) => error switch
    {
        OperationCanceledException => "stopped",
        ApiException refused => $"refused {refused.ResponseStatusCode}",
        HttpRequestException { StatusCode: { } status } => $"refused {(int)status}",
        HttpRequestException lost => $"no answer: {lost.HttpRequestError}",
        // The generated client's own, for a server that stays busy.
        AggregateException busy => Failure(busy.InnerExceptions[^1]),
        JsonException => "unreadable",
        _ => error.ToString(),
    };

    private static async Task<string> OutcomeAsync(Func<Task<object?>> call, Func<Exception, string> failure)
    {
        try
        {
            return SessionComparison.Text(await call().WaitAsync(TimeSpan.FromSeconds(30)));
        }
        catch (Exception error)
        {
            return failure(error);
        }
    }

    /// <summary>
    /// The badges, and what was asked for them. Both documents are asked for at once, and a renewed login asks for both again,
    /// where only the rejected one was: so neither the order counts nor how often, but who asks.
    /// </summary>
    private static async Task<(string Outcome, string[] Asked)> OverlaysAsync(bool today,
        Func<LoopbackApiRequest, ISessionClient, LoopbackApiAnswer?> answer, string? profile = "viewer")
    {
        ISessionClient? client = null;
        using var server = LoopbackApiServer.Of(request => Task.FromResult(answer(request, client!)));
        using var _ = client = SessionComparison.SignedIn(today, server.Uri);
        if (profile is null) client.UseProfile(null);
        var outcome = await OutcomeAsync(client.Menu.CardOverlaysAsync, Failure);
        return (outcome, server.Requests.Where(request => request.Method == "GET").Select(request => $"{request.Target} as {request.Headers.GetValueOrDefault("X-Profile-Id")} "
            + $"{request.Headers.GetValueOrDefault("X-Profile-Token")} {request.Headers.GetValueOrDefault("Accept")}")
            .Distinct().Order(StringComparer.Ordinal).ToArray());
    }

    private static async Task<(string Outcome, string[] Asked)> SameOverlaysAsync(object about,
        Func<LoopbackApiRequest, ISessionClient, LoopbackApiAnswer?> answer, string? profile = "viewer")
    {
        var expected = await OverlaysAsync(true, answer, profile);
        var actual = await OverlaysAsync(false, answer, profile);
        Assert.True(expected.Outcome == actual.Outcome, $"With {about}: {expected.Outcome} is not {actual.Outcome}");
        Assert.Equal(expected.Asked, actual.Asked);
        return actual;
    }

    [Theory]
    [InlineData(OverlayConfig)]
    [InlineData(ChosenOverlays)]
    public async Task BadgesAreReadAsBeforeWhateverTheServerAnswers(string path)
    {
        foreach (var answer in SessionComparison.Answers(Document))
            await SameOverlaysAsync(answer, (request, _) => request.Path == path ? answer : Document);
    }

    [Fact]
    public async Task BothDocumentsMakeTheBadges()
    {
        var (both, asked) = await SameOverlaysAsync("both", (_, _) => Document);
        Assert.Contains("\"Source\":\"profile\"", both);
        Assert.Equal([$"{OverlayConfig} as viewer viewer-proof application/json",
            $"{ChosenOverlays}?keys=ui.card_overlays&keys=ui.card_overlays_enabled as viewer viewer-proof application/json"], asked);

        // Both fail: the server's document counts.
        var (failed, _) = await SameOverlaysAsync("two failures", (request, _) => new(request.Path == OverlayConfig ? 500 : 403));
        Assert.Equal("refused 500", failed);

        var (servers, one) = await SameOverlaysAsync("no profile", (_, _) => Document, profile: null);
        Assert.DoesNotContain("\"Source\":\"profile\"", servers);
        Assert.Equal([$"{OverlayConfig} as   application/json"], one);
    }

    [Fact]
    public async Task BadgesOfAViewerWhoLeftAreDropped()
    {
        var (outcome, _) = await SameOverlaysAsync("a profile switch", (request, client) =>
        {
            if (request.Path == ChosenOverlays) client.UseProfile("other");
            return Document;
        });
        Assert.Equal("stopped", outcome);
    }

    [Fact]
    public async Task LibraryTabsAreReadAsBeforeWhateverTheServerAnswers()
    {
        foreach (var answer in SessionComparison.Answers(Document).Append(LoopbackApiAnswer.Lost))
        {
            await SessionComparison.SameAsync(request => request.Path == Libraries ? answer : Document, client => client.Menu.LibraryTabsAsync());
        }
        for (var seed = 0; seed < 200; seed++)
        {
            var answer = OddLibraries(new Random(seed));
            await SessionComparison.SameAsync(_ => answer, client => client.Menu.LibraryTabsAsync());
        }
        // Nobody chose a profile yet.
        await SessionComparison.SameAsync(_ => Document, client =>
        {
            client.UseProfile(null);
            return client.Menu.LibraryTabsAsync();
        });
    }

    /// <summary>No order that isn't a whole number: the generated client failed the whole answer then. Now it is none, as in Settings.</summary>
    private static string OddLibraries(Random random)
    {
        string Pick(params string[] values) => values[random.Next(values.Length)];
        var libraries = Enumerable.Range(0, random.Next(6)).Select(index => $$"""
            {"id":{{Pick($"\"{index}\"", $"\"{index}\"", "null", "7")}},"name":{{Pick($"\"Library {index}\"", "null", "true")}},
             "type":{{Pick("\"movies\"", "\" Movie \"", "\"tv\"", "\"mixed\"", "\"music\"", "\"audiobook\"", "\"ebooks\"", "null", "1")}},
             "sort_order":{{Pick("0", "1", "1", "2", "-3", "null", "\"4\"")}},"extra":{"a":[1]} }
            """);
        return $$"""{"items":[{{string.Join(',', libraries)}}]}""";
    }

    /// <summary>A failed dismissal leaves the card where it is and says so, whatever went wrong.</summary>
    [Fact]
    public async Task ADismissalIsSentAndFailsAsBefore()
    {
        var stamp = new DateTimeOffset(2026, 12, 23, 8, 7, 6, TimeSpan.FromHours(-6));
        MediaCard[] cards =
        [
            Card, Card with { ProgressUpdatedAt = stamp }, Card with { ProgressUpdatedAt = stamp.AddTicks(1234567), SeriesId = null },
            Card with { ProgressUpdatedAt = stamp.ToUniversalTime().AddMilliseconds(120) },
        ];
        foreach (var card in cards)
        {
            var sent = await SessionComparison.SameAsync(_ => new LoopbackApiAnswer(204), client => client.Menu.DismissAsync(card));
            Assert.Equal("\"dismissed\"", sent.Result);
        }
        foreach (var answer in SessionComparison.Answers(Document).Append(LoopbackApiAnswer.Lost))
        {
            // The generated client took a redirect to nowhere for a success.
            if (answer.Status is 301 or 302 or 304) continue;
            var outcome = await SessionComparison.SameAsync(request => request.Method == "PUT" ? answer : Document,
                async client => await OutcomeAsync(() => client.Menu.DismissAsync(Card), _ => "failed"));
            Assert.Equal(answer.Status is >= 200 and < 300 ? "\"\\u0022dismissed\\u0022\"" : "\"failed\"", outcome.Result);
        }
    }
}
