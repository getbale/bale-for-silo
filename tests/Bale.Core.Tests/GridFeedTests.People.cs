using System.Text.Json;
using System.Text.Json.Serialization;
using Bale.Core.Api.Models;
using Bale.Core.Browse;
using Bale.Core.Detail;
using Bale.Core.People;
using Microsoft.Kiota.Abstractions;

namespace Bale.Core.Tests;

// Search's people, the Person page's header and filters, and the Filter panel's values.
public sealed partial class GridFeedTests
{
    private static readonly DateOnly Today = new(2026, 12, 22);
    private static readonly JsonSerializerOptions ByAddress = new() { Converters = { new AddressConverter() } };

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
        SameCallAsync(answer, client => client.Browse.SearchPeopleAsync(query, type, audiobooks), client => client.Grids.SearchPeopleAsync(query, type, audiobooks));

    /// <summary>A server that scopes people, with these for the videos and those for the audiobooks.</summary>
    private static Answer People(string video, string? audiobook = null, string capabilities = """{"people_media_scope":true}""") => request =>
        (200, request.Path.EndsWith("/capabilities", StringComparison.Ordinal) ? capabilities
            : Query(request)["media_scope"] == "audiobook" ? audiobook ?? video : video);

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
            if (Query(request).TryGetValue("media_scope", out var scope)) asked.Add(scope);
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
        const string Name = "Näme O'x";
        Assert.Equal(id, await SameCallAsync(_ => (200, json), client => client.People.ResolveAsync(new CastMember(Name, null, null)),
            client => client.Grids.ResolvePersonAsync(Name)));
        Assert.Null(await SameCallAsync(_ => (500, """{"title":"Down"}"""), client => client.People.ResolveAsync(new CastMember(Name, null, null)),
            client => client.Grids.ResolvePersonAsync(Name)));
    }

    private static async Task<PersonFacts> ProfileTodayAsync(SiloClient client, string id)
    {
        var person = await client.People.GetAsync(id);
        return new(person.Id, person.Name, person.Initials, person.PhotoUrl, person.Bio, person.Metadata(Today).ToArray());
    }

    private static Task<PersonFacts?> SameProfileAsync(string json, string id = "p/1") => SameCallAsync(_ => (200, json),
        client => ProfileTodayAsync(client, id), client => client.Grids.PersonProfileAsync(id, Today));

    [Theory]
    [InlineData("""{"id":"9","name":"A Person","photo_url":"/p.jpg","bio":" Text... ","birth_date":"1970-12-22","birthplace":" Here "}""")]
    [InlineData("""{"name":" a person third ","birth_date":"1970-12-23"}""")]
    [InlineData("""{"name":"single","birth_date":"1900-02-28","death_date":"1999-02-27"}""")]
    [InlineData("""{"name":"ß ǆx","birth_date":"2000-02-29","death_date":"2001-02-28"}""")]
    [InlineData("""{"name":"tab\there","death_date":"2001-02-28"}""")]
    [InlineData("""{"name":"ſ é","birth_date":"2030-01-01","birthplace":" "}""")]
    [InlineData("""{"name":"","birth_date":"0987-01-02","birthplace":""}""")]
    [InlineData("""{"name":null,"birth_date":"2030-01-01","death_date":"2020-01-01"}""")]
    [InlineData("{}")]
    [InlineData("null")]
    [InlineData("")]
    [InlineData("[]")]
    public async Task AProfileIsWrittenTheSame(string json) => await SameProfileAsync(json);

    [Fact]
    public async Task RandomProfilesAreTheSame()
    {
        var rng = new Random(43000);
        var answers = new CatalogAnswerGenerator(rng);
        var json = "";
        using var server = new LoopbackApiServer(_ => (200, json));
        using var old = SignedIn(server);
        using var client = SignedIn(server);
        var parts = new[] { "A biography", ".", "...", "…", " ", "\u2028", "\n", "?", "1", "é", "日", "😀", "Description above from the Wikipedia",
            "DESCRIPTION ABOVE FROM THE WIKIPEDIA article", "x" };
        string? Date() => answers.Pick(null, $"{rng.Next(1, 2060):D4}-{rng.Next(1, 13):D2}-{rng.Next(1, 29):D2}");
        for (var i = 0; i < 300; i++)
        {
            // C# takes half of a character outside the BMP as an initial, which no text can carry.
            var name = answers.Text().Replace("😀", "").Replace("𐐨", "");
            json = JsonSerializer.Serialize(new
            {
                id = answers.Pick(null, "9", ""), name, photo_url = answers.Pick(null, answers.Url()), birthplace = answers.Text(),
                bio = string.Concat(Enumerable.Range(0, rng.Next(0, 6)).Select(_ => answers.Pick(parts))), birth_date = Date(), death_date = Date(),
            });
            await SameCallAsync(server, old, client, c => ProfileTodayAsync(c, "p"), c => c.Grids.PersonProfileAsync("p", Today));
        }
    }

    [Fact]
    public async Task ARefusedProfileKeepsTheServersWords()
    {
        await SameCallAsync(_ => (404, """{"title":"Not found","detail":"No such person"}"""), client => ProfileTodayAsync(client, "p"),
            client => client.Grids.PersonProfileAsync("p", Today));
        using var server = new LoopbackApiServer(_ => (404, """{"title":"Not found","detail":"No such person"}"""));
        using var client = SignedIn(server);
        Assert.Equal("No such person", (await Assert.ThrowsAsync<Problem>(() => client.Grids.PersonProfileAsync("p", Today))).Detail);
    }

    [Fact]
    public async Task APersonsFiltersNeedTitlesAndLibraries()
    {
        var libraries = new[] { """{"items":[{"type":"audiobooks"},{"type":"Music"}]}""", """{"items":[{"type":"audiobook "},{"type":"AUDIO"},{}]}""", """{"items":[]}""", "{}", "!500" };
        var totals = new[] { "0", "1", "null", "-1", "!403" };
        var rng = new Random(44000);
        (int, string) Of(string answer) => answer[0] == '!' ? (int.Parse(answer[1..]), """{"title":"Failed"}""") : (200, answer);
        for (var i = 0; i < 60; i++)
        {
            var library = libraries[i % libraries.Length];
            var found = new[] { "movie", "series", "audiobook", "music" }.ToDictionary(type => type, _ => totals[rng.Next(totals.Length)]);
            Answer answer = request => request.Path.EndsWith("/libraries", StringComparison.Ordinal) ? Of(library)
                : Of(found[Query(request)["type"]] is ['!', ..] failure ? failure : "{\"total\":" + found[Query(request)["type"]] + "}");
            var audiobooks = rng.Next(3) != 0;
            var filters = await SameCallAsync(answer, client => client.People.FiltersAsync("p/1", audiobooks), client => client.Grids.PersonFiltersAsync("p/1", audiobooks));
            Assert.Equal(PersonMediaFilter.All, filters![0]);
        }
    }

    private static LibraryFacetValues Values(CatalogFilters? filters)
    {
        string[] Of(LibraryFacet facet) => facet.Options(filters).Select(option => option.Value).ToArray();
        return new(Of(LibraryFacet.Genre), Of(LibraryFacet.ContentRating), Of(LibraryFacet.Resolution), Of(LibraryFacet.Studio), Of(LibraryFacet.Network),
            Of(LibraryFacet.Country), Of(LibraryFacet.AudioLanguage), Of(LibraryFacet.SubtitleLanguage), Of(LibraryFacet.OriginalLanguage),
            Of(LibraryFacet.Author), Of(LibraryFacet.Narrator), Of(LibraryFacet.Series));
    }

    [Theory]
    [InlineData("7", null, false, null)]
    [InlineData(null, "c 1", false, null)]
    [InlineData(null, "c1", true, null)]
    [InlineData("7", "c1", true, "favorites")]
    [InlineData(null, null, true, "watchlist")]
    [InlineData(null, null, false, "other")]
    public async Task TheFilterPanelsValuesAreTheSame(string? libraryId, string? collectionId, bool user, string? list)
    {
        const string All = """
            {"genres":["Drama","Sci-Fi & Fantasy"],"content_ratings":["PG"],"studios":["S",""],"networks":["N"],"countries":["C"],"original_languages":["en"],
             "authors":["A"],"narrators":["R"],"series":["E"],"technical":{"resolutions":["4K"],"audio_languages":["de"],"subtitle_languages":["fr","é"]}}
            """;
        Task<LibraryFacetValues?> SameAsync(int status, string json) => SameCallAsync(_ => (status, json),
            async client => Values(await client.LibraryBrowse.FiltersAsync(libraryId, collectionId, user, default, list)),
            client => client.Grids.FiltersAsync(libraryId, collectionId, user, list));
        Assert.Equal("fr", (await SameAsync(200, All))!.SubtitleLanguages[0]);
        foreach (var json in new[] { "{}", "null", "", """{"genres":null,"technical":null,"series":[]}""" })
            Assert.Empty((await SameAsync(200, json))!.Genres);
        Assert.Null(await SameAsync(403, """{"title":"Forbidden"}"""));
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
            cancel => client.Grids.SearchPeopleAsync("x", null, true, cancel), cancel => client.Grids.ResolvePersonAsync("x", cancel),
            cancel => client.Grids.PersonProfileAsync("p", Today, cancel), cancel => client.Grids.PersonFiltersAsync("p", true, cancel),
            cancel => client.Grids.FiltersAsync("7", cancellationToken: cancel),
        }) await Assert.ThrowsAnyAsync<OperationCanceledException>(() => call(cancelled.Token));
        Assert.Empty(server.Requests);
    }
}
