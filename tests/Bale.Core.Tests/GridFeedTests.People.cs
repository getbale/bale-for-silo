using System.Text.Json;
using System.Text.Json.Serialization;
using Bale.Core.Api.Models;
using Bale.Core.Browse;
using Bale.Core.Detail;
using Bale.Core.Tests.Reference;

namespace Bale.Core.Tests;

// Search's people and a cast credit's.
public sealed partial class GridFeedTests
{
    private static readonly DateOnly Today = new(2026, 12, 22);
    internal static readonly JsonSerializerOptions ByAddress = new() { Converters = { new AddressConverter() } };

    /// <summary>Writes what an address is requested as, not the text it was made from.</summary>
    private sealed class AddressConverter : JsonConverter<Uri>
    {
        public override Uri Read(ref Utf8JsonReader reader, Type type, JsonSerializerOptions options) => throw new NotSupportedException();
        public override void Write(Utf8JsonWriter writer, Uri value, JsonSerializerOptions options) => writer.WriteStringValue(value.AbsoluteUri);
    }

    /// <summary>Asks both; they give the same, whatever the order of the requests, or fail the same way.</summary>
    internal static async Task<T?> SameCallAsync<T>(LoopbackApiServer server, SiloClient old, SiloClient client, Func<SiloClient, Task<T>> today,
        Func<SiloClient, Task<T>> now)
    {
        T? expected = default, actual = default;
        var start = server.Requests.Length;
        var expectedError = await Record.ExceptionAsync(async () => expected = await today(old));
        var middle = server.Requests.Length;
        var error = await Record.ExceptionAsync(async () => actual = await now(client));
        var asked = server.Requests;
        Assert.Equal(Asked(asked[start..middle]).Order(StringComparer.Ordinal), Asked(asked[middle..]).Order(StringComparer.Ordinal));
        AssertSameError(expectedError, error);
        Assert.Equal(JsonSerializer.Serialize(expected, ByAddress), JsonSerializer.Serialize(actual, ByAddress));
        return actual;
    }

    internal static async Task<T?> SameCallAsync<T>(Answer answer, Func<SiloClient, Task<T>> today, Func<SiloClient, Task<T>> now)
    {
        using var server = new LoopbackApiServer(request => answer(request));
        using var old = SignedIn(server);
        using var client = SignedIn(server);
        return await SameCallAsync(server, old, client, today, now);
    }

    private static Task<IReadOnlyList<SearchPerson>?> SamePeopleAsync(Answer answer, string query, string? type = null, bool audiobooks = false) =>
        SameCallAsync(answer, client => PeopleReference.Of(client).SearchPeopleAsync(query, type, audiobooks), client => client.Grids.SearchPeopleAsync(query, type, audiobooks));

    /// <summary>A server that scopes people, with these for the videos and those for the audiobooks.</summary>
    private static Answer People(string video, string? audiobook = null, string capabilities = """{"people_media_scope":true}""") => request =>
        (200, request.Path.EndsWith("/capabilities", StringComparison.Ordinal) ? capabilities
            : request.Query["media_scope"] == "audiobook" ? audiobook ?? video : video);

    [Theory]
    [InlineData(null, false, "video")]
    [InlineData(null, true, "audiobook", "video")]
    [InlineData("movie", true, "movie")]
    [InlineData("series", false, "series")]
    [InlineData("audiobook", false, "audiobook")]
    [InlineData("music", false, "video")]
    public async Task PeopleAreAskedForInTheirScopes(string? type, bool audiobooks, params string[] scopes)
    {
        var asked = new System.Collections.Concurrent.ConcurrentBag<string>();
        var answer = People("""{"items":[{"id":"7","name":"Nolan","photo_url":"/art/p.jpg?sig=1"},{"id":"","name":"No id"},{"name":"None"},{"id":"8"}]}""");
        var people = await SamePeopleAsync(request =>
        {
            if (request.Query.TryGetValue("media_scope", out var scope)) asked.Add(scope);
            return answer(request);
        }, " nolan  é&", type, audiobooks);
        Assert.Equal(["7", "8"], people!.Select(person => person.Id).Order());
        Assert.Equal(scopes, asked.Distinct().Order());
    }

    [Fact]
    public async Task PeopleOfTwoScopesAreRankedAndListedOnce()
    {
        const string Video = """
            {"items":[{"id":"10","name":"Nolan"},{"id":"2","name":"nolan"},{"id":"3","name":"alpha"},{"id":"x2","name":"Beta"},{"id":"x1","name":"beta"},
             {"id":"99999999999999999999","name":"Beta"},{"id":"-5","name":"Beta"},{"id":"4","name":"Beta"}]}
            """;
        var many = string.Join(",", Enumerable.Range(20, 30).Select(id => $$"""{"id":"{{id}}","name":"Zed"}"""));
        var people = await SamePeopleAsync(People(Video, """{"items":[{"id":"2","name":"Other"},{"id":"1","name":" NOLAN "},""" + many + "]}"), "nolan", null, true);
        Assert.Equal(20, people!.Count);
        // One scope keeps the server's order, cut to the row.
        var single = await SamePeopleAsync(People("{\"items\":[" + many + "]}"), "nolan");
        Assert.Equal(("20", 20), (single![0].Id, single.Count));
    }

    [Fact]
    public async Task PeopleThatCannotBeLookedUpAreNone()
    {
        const string Found = """{"items":[{"id":"9","name":"Zed"},{"id":"2","name":"Alpha"}]}""";
        foreach (var query in new[] { "", " \t " })
            Assert.Empty((await SamePeopleAsync(People(Found), query, null, true))!);
        foreach (var capabilities in new[] { "{}", """{"people_media_scope":false}""", """{"people_media_scope":"yes"}""", "null", "" })
            Assert.Empty((await SamePeopleAsync(People(Found, null, capabilities), "x", null, true))!);
        foreach (var partial in new[] { """{"has_more":true}""", """{"next_cursor":"n"}""" })
        {
            var cut = """{"items":[{"id":"1","name":"Hidden"}],"page":""" + partial + "}";
            Assert.Empty((await SamePeopleAsync(People(cut), "x", null, true))!);
            // The other list alone keeps its order.
            Assert.Equal(["9", "2"], (await SamePeopleAsync(People(cut, Found), "x", null, true))!.Select(person => person.Id));
        }
        Assert.Equal(2, (await SamePeopleAsync(People("""{"items":[{"id":"1"},{"id":"2"}],"page":{"has_more":false,"next_cursor":" "}}"""), "x"))!.Count);
        foreach (var refused in new[] { "/capabilities", "/people" })
            Assert.Empty((await SamePeopleAsync(request => request.Path.EndsWith(refused, StringComparison.Ordinal)
                ? (403, """{"title":"Forbidden"}""") : People(Found)(request), "x", null, true))!);
    }

    [Theory]
    [InlineData("""{"items":[{"id":"first","name":"Similar"},{"id":"exact","name":"NÄME o'x"}]}""", "exact")]
    [InlineData("""{"items":[{"id":"first","name":"Similar"},{"id":"second"}]}""", "first")]
    [InlineData("""{"items":[{"id":"first"},{"name":"näme O'X"}]}""", null)]
    [InlineData("""{"items":[]}""", null)]
    [InlineData("{}", null)]
    [InlineData("""{"items":[{"id":"a","name":"näme o'x"}],"page":{"has_more":true}}""", null)]
    [InlineData("""{"items":[{"id":"a","name":"näme o'x"}],"page":{"next_cursor":"n"}}""", null)]
    public async Task ACreditFindsItsPersonByName(string json, string? id)
    {
        var member = new CastMember("Näme O'x", null, null);
        Assert.Equal(id, await SameCallAsync(_ => (200, json), client => PeopleReference.Of(client).ResolveAsync(member),
            client => client.Grids.ResolvePersonAsync(member)));
        Assert.Null(await SameCallAsync(_ => (500, """{"title":"Down"}"""), client => PeopleReference.Of(client).ResolveAsync(member),
            client => client.Grids.ResolvePersonAsync(member)));
    }

    [Fact]
    public async Task AStoppedLookupSendsNothing()
    {
        using var server = new LoopbackApiServer(_ => (200, "{}"));
        using var client = SignedIn(server);
        using var cancelled = new CancellationTokenSource();
        cancelled.Cancel();
        foreach (var call in new Func<CancellationToken, Task>[]
        {
            cancel => client.Grids.SearchPeopleAsync("x", null, true, cancel), cancel => client.Grids.ResolvePersonAsync(new CastMember("x", null, null), cancel),
        }) await Assert.ThrowsAnyAsync<OperationCanceledException>(() => call(cancelled.Token));
        Assert.Empty(server.Requests);
    }
}
