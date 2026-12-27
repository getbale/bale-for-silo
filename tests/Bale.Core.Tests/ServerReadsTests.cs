using System.Diagnostics;
using Bale.Core.Auth;
using Bale.Core.Connection;
using Bale.Core.Tests.Reference;

namespace Bale.Core.Tests;

/// <summary>
/// How a server presents itself, read by Rust and by the class as it was (Reference/ServerBrandingReference.cs), each from a
/// server of its own that answers alike. The rest of what a server tells everyone is Rust's alone
/// (native/bale-core/src/server_probe/tests.rs).
/// </summary>
public class ServerReadsTests
{
    private const string JellyfinProblem = "https://siloserver.org/docs/api/v2/problems/jellyfin_compat_endpoint";

    private const string Document = """
        {"api_major":2,"server_version":"1f11c118+dirty","contract_digest":"d","links":{"openapi":"/o","capabilities":"/c"},
        "server_id":"deployment","server_name":" Family Media ","mark_url":" /mark?v=1 ","accent_color":"#123","title":"T","detail":"Look again"}
        """;

    private static readonly LoopbackApiAnswer Legacy = new(404, "404 page not found\n", "text/plain");

    /// <summary>The result, and what the server was asked.</summary>
    private static async Task<(string Results, string Requests)> ReadAsync(bool today, Func<LoopbackApiRequest, LoopbackApiAnswer?> answer)
    {
        using var server = LoopbackApiServer.Of(request => Task.FromResult(answer(request)));
        var address = new Uri(server.Uri, "first/");
        var result = today ? await ServerBrandingReference.FetchAsync(address) : await ServerBranding.FetchAsync(address);
        return (SessionComparison.Text(result).Replace(server.Uri.Authority, "server"),
            string.Join("\n\n", server.Requests.Select(Describe)));
    }

    /// <summary>The request as it was sent. The branding used not to say that it wants JSON; Rust's requests always do.</summary>
    private static string Describe(LoopbackApiRequest request)
    {
        var headers = request.Headers.Select(header => (Name: header.Key.ToLowerInvariant(), header.Value))
            .Where(header => header.Name is not ("host" or "accept")).Select(header => $"{header.Name}: {header.Value}").Order(StringComparer.Ordinal);
        return $"{request.Method} {request.Target}\n{string.Join('\n', headers)}\n{request.Body}";
    }

    private static async Task<string> SameAsync(Func<LoopbackApiRequest, LoopbackApiAnswer?> answer)
    {
        var today = ReadAsync(true, answer);
        var rust = ReadAsync(false, answer);
        await Task.WhenAll(today, rust);
        Assert.Equal((await today).Requests, (await rust).Requests);
        Assert.Equal((await today).Results, (await rust).Results);
        return (await rust).Results;
    }

    [Fact]
    public async Task AServersAnswersAreReadAsBefore()
    {
        var results = await SameAsync(_ => Document);
        Assert.Contains("Family Media", results);
        Assert.Contains("/first/mark?v=1", results);
    }

    /// <summary>Every status with every kind of body.</summary>
    [Fact]
    public async Task EveryAnswerMeansWhatItMeant()
    {
        LoopbackApiAnswer[] answers =
        [
            .. SessionComparison.Answers(Document), Legacy, LoopbackApiAnswer.Lost,
            .. new[] { 200, 403, 404 }.SelectMany(status => new[] { "application/problem+json", "Application/Problem+JSON; x=y", "application/json" }
                .Select(type => new LoopbackApiAnswer(status, $$"""{"type":"{{JellyfinProblem}}","LoginDisclaimer":"Silo provides Jellyfin-compatible app support."}""", type))),
        ];
        foreach (var answer in answers)
        {
            await SameAsync(_ => answer);
        }
    }

    [Fact]
    public async Task OddAnswersAreReadAsBefore()
    {
        var generator = new CatalogAnswerGenerator(new Random(20261223));
        for (var round = 0; round < 400; round++)
        {
            var answer = generator.ServerAnswer();
            await SameAsync(_ => answer);
        }
    }

    /// <summary>The server was already chosen, so it may send a request on.</summary>
    [Theory]
    [InlineData(301)]
    [InlineData(302)]
    [InlineData(303)]
    [InlineData(307)]
    [InlineData(308)]
    public async Task ARedirectIsFollowedAsBefore(int status)
    {
        foreach (var leaves in new[] { false, true })
        {
            var asked = new List<string>();
            foreach (var today in new[] { true, false })
            {
                using var elsewhere = LoopbackApiServer.Of(_ => Task.FromResult<LoopbackApiAnswer?>(Document));
                var target = leaves ? elsewhere.Uri.AbsoluteUri + "moved" : "/moved/here?x=1";
                var (results, requests) = await ReadAsync(today, request => request.Path == "/moved/here" ? Document
                    : new LoopbackApiAnswer(status, "") { Headers = [("Location", target)] });
                var others = string.Join("\n\n", elsewhere.Requests.Select(Describe));
                Assert.Equal(leaves ? 1 : 0, elsewhere.Requests.Length);
                asked.Add($"{results}\n{requests}\n{others}".Replace(elsewhere.Uri.Authority, "elsewhere"));
            }
            Assert.Equal(asked[0], asked[1]);
            Assert.Contains("Family Media", asked[1]);
        }
    }

    [Theory]
    [InlineData(64 * 1024)]
    [InlineData(64 * 1024 + 1)]
    public async Task ALongAnswerIsReadAsBefore(int length)
    {
        var answer = Document.TrimEnd()[..^1] + ",\"more\":\"";
        answer += new string('x', length - answer.Length - 2) + "\"}";
        Assert.Equal(length, answer.Length);
        foreach (var status in new[] { 200, 404, 502 })
        {
            await SameAsync(_ => new LoopbackApiAnswer(status, answer));
        }
    }

    [Fact]
    public async Task ASilentServerIsGivenUpAsBefore()
    {
        using var silent = LoopbackApiServer.Of(_ => Task.FromResult<LoopbackApiAnswer?>(null));
        var clock = Stopwatch.StartNew();
        var results = await Task.WhenAll(ServerBrandingReference.FetchAsync(silent.Uri), ServerBranding.FetchAsync(silent.Uri));

        Assert.Equal(new ServerBranding?[2], results);
        Assert.True(clock.Elapsed > TimeSpan.FromSeconds(5), $"{clock.Elapsed}");
    }

    [Fact]
    public async Task AnAddressWithoutAnyServerIsLeftAsBefore()
    {
        using var nobody = new LoopbackRefusingPort();
        Assert.Null(await ServerBrandingReference.FetchAsync(nobody.Uri));
        Assert.Null(await ServerBranding.FetchAsync(nobody.Uri));
    }

    /// <summary>
    /// The rule for a mark that was saved, and for the one a server gives. Not two slashes at its start: .NET takes the rest for
    /// a file on Linux, though not on the console. Nor what follows a "#", which Rust drops and no server sees.
    /// </summary>
    [Fact]
    public void AMarkIsResolvedAsBefore()
    {
        var generator = new CatalogAnswerGenerator(new Random(20261224));
        Uri[] servers = [new("https://art.example/silo/"), new("https://art.example"), new("http://art.example:80/a b/ü"), new("https://cdn.example:8443/x/y")];
        var resolved = 0;
        for (var round = 0; round < 20_000; round++)
        {
            var server = generator.Pick(servers);
            var value = generator.Pick("", "", "", "/", " ", "../", "./") + generator.Url();
            if (value.Trim().StartsWith("//", StringComparison.Ordinal)) continue;
            var expected = ServerBrandingReference.ResolveAsset(server, value)?.GetLeftPart(UriPartial.Query);
            Assert.True(expected == ServerBranding.ResolveAsset(server, value)?.AbsoluteUri, $"{server} {value}: {expected}");
            if (expected is not null) resolved++;
        }
        Assert.InRange(resolved, 5_000, 19_000);
        Assert.Null(ServerBranding.ResolveAsset(servers[0], null));
    }
}
