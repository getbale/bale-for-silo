using System.Diagnostics;
using Bale.Core.Auth;
using Bale.Core.Connection;
using Bale.Core.Tests.Reference;

namespace Bale.Core.Tests;

/// <summary>
/// What a server tells everyone, read by Rust and by the classes as they were (Reference/ServerSetupProbeReference.cs,
/// ServerDiscoveryProbeReference.cs, ServerBrandingReference.cs), each from a server of its own that answers alike.
/// </summary>
public class ServerReadsTests
{
    private const string Info = "/api/v2/system/info", Setup = "/api/v2/system/setup", Signup = "/api/v2/auth/signup",
        Identity = "/api/v2/system/identity", Branding = "/api/v2/theme/branding", JellyfinBranding = "/Branding/Configuration";
    private const string JellyfinProblem = "https://siloserver.org/docs/api/v2/problems/jellyfin_compat_endpoint";

    /// <summary>Fits every question.</summary>
    private const string Document = """
        {"api_major":2,"server_version":"1f11c118+dirty","contract_digest":"d","links":{"openapi":"/o","capabilities":"/c"},"needs_setup":false,
        "enabled":true,"server_id":"deployment","server_name":" Family Media ","mark_url":" /mark?v=1 ","accent_color":"#123","title":"T","detail":"Look again"}
        """;

    private static readonly LoopbackApiAnswer Legacy = new(404, "404 page not found\n", "text/plain");

    /// <summary>All reads of two addresses on one server: their results, what was logged, and what the server was asked.</summary>
    private static async Task<(string Results, string Requests)> ReadAsync(bool today, Func<LoopbackApiRequest, LoopbackApiAnswer?> answer,
        bool setup = true, bool others = true)
    {
        using var server = LoopbackApiServer.Of(request => Task.FromResult(answer(request)));
        Uri[] addresses = [new(server.Uri, "first/"), new(server.Uri, "last")];
        var address = addresses[0];
        var results = new List<object?>();
        if (today)
        {
            using var probe = new ServerSetupProbeReference(results.Add);
            using var discovery = new ServerDiscoveryProbeReference(address);
            if (setup) results.Add(await probe.ProbeAsync(addresses));
            if (others)
            {
                results.AddRange([await probe.VersionAsync(address), await probe.IdentityAsync(address), await probe.NameAsync(address)]);
                results.AddRange([await discovery.ProbeAsync(CancellationToken.None), await ServerBrandingReference.FetchAsync(address)]);
            }
        }
        else
        {
            using var probe = new ServerSetupProbe(results.Add);
            using var discovery = new ServerDiscoveryProbe(address);
            if (setup) results.Add(await probe.ProbeAsync(addresses));
            if (others)
            {
                results.AddRange([await probe.VersionAsync(address), await probe.IdentityAsync(address), await probe.NameAsync(address)]);
                results.AddRange([await discovery.ProbeAsync(CancellationToken.None), await ServerBranding.FetchAsync(address)]);
            }
        }
        return (string.Join('\n', results.Select(SessionComparison.Text)).Replace(server.Uri.Authority, "server"),
            string.Join("\n\n", server.Requests.Select(Describe)));
    }

    /// <summary>The request as it was sent. The branding used not to say that it wants JSON; Rust's requests always do.</summary>
    private static string Describe(LoopbackApiRequest request)
    {
        var ignored = request.Headers.ContainsKey("Cache-Control") ? "host" : "host, accept";
        var headers = request.Headers.Select(header => (Name: header.Key.ToLowerInvariant(), header.Value))
            .Where(header => !ignored.Split(", ").Contains(header.Name)).Select(header => $"{header.Name}: {header.Value}").Order(StringComparer.Ordinal);
        return $"{request.Method} {request.Target}\n{string.Join('\n', headers)}\n{request.Body}";
    }

    private static async Task<string> SameAsync(Func<LoopbackApiRequest, LoopbackApiAnswer?> answer, bool setup = true, bool others = true)
    {
        var today = ReadAsync(true, answer, setup, others);
        var rust = ReadAsync(false, answer, setup, others);
        await Task.WhenAll(today, rust);
        Assert.Equal((await today).Requests, (await rust).Requests);
        Assert.Equal((await today).Results, (await rust).Results);
        return (await rust).Results;
    }

    private static string Question(LoopbackApiRequest request) => request.Path[(request.Path.IndexOf('/', 1))..];

    [Fact]
    public async Task AServersAnswersAreReadAsBefore()
    {
        var results = await SameAsync(_ => Document);
        Assert.Contains("contract=V2", results);
        Assert.Contains("deployment", results);
        Assert.Contains("Family Media", results);
        Assert.Contains("/first/mark?v=1", results);
    }

    /// <summary>Every status with every kind of body, for one question after the other.</summary>
    [Theory]
    [InlineData(Info)]
    [InlineData(Setup)]
    [InlineData(Signup)]
    [InlineData(Identity)]
    [InlineData(Branding)]
    [InlineData(JellyfinBranding)]
    public async Task EveryAnswerMeansWhatItMeant(string question)
    {
        LoopbackApiAnswer[] answers =
        [
            .. SessionComparison.Answers(Document), Legacy, LoopbackApiAnswer.Lost,
            .. new[] { 200, 403, 404 }.SelectMany(status => new[] { "application/problem+json", "Application/Problem+JSON; x=y", "application/json" }
                .Select(type => new LoopbackApiAnswer(status, $$"""{"type":"{{JellyfinProblem}}","LoginDisclaimer":"Silo provides Jellyfin-compatible app support."}""", type))),
        ];
        foreach (var answer in answers)
        {
            await SameAsync(request => Question(request) == question ? answer
                    : Question(request) == Info && question == JellyfinBranding ? Legacy : Document,
                setup: question != Branding, others: question is Info or Identity or Branding);
        }
    }

    [Fact]
    public async Task OddAnswersAreReadAsBefore()
    {
        var generator = new CatalogAnswerGenerator(new Random(20261223));
        for (var round = 0; round < 400; round++)
        {
            var answers = new[] { Info, Setup, Signup, Identity, Branding, JellyfinBranding }.ToDictionary(question => question, _ => generator.ServerAnswer());
            await SameAsync(request => answers[Question(request)]);
        }
    }

    /// <summary>Only an address that was already chosen may send a request on.</summary>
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
                Assert.Equal(leaves ? 2 : 0, elsewhere.Requests.Length);
                asked.Add($"{results}\n{requests}\n{others}".Replace(elsewhere.Uri.Authority, "elsewhere"));
            }
            Assert.Equal(asked[0], asked[1]);
            Assert.Contains("true", asked[1]);
        }
    }

    /// <summary>LanServerProbe: an address that may be anything can't keep Bale reading.</summary>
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
            await SameAsync(request => Question(request) == Info ? Legacy : new LoopbackApiAnswer(status, answer));
        }
    }

    [Fact]
    public async Task ASilentServerIsGivenUpAsBefore()
    {
        using var silent = LoopbackApiServer.Of(_ => Task.FromResult<LoopbackApiAnswer?>(null));
        using var reference = new ServerSetupProbeReference();
        using var probe = new ServerSetupProbe();
        using var discoveryReference = new ServerDiscoveryProbeReference(silent.Uri);
        using var discovery = new ServerDiscoveryProbe(silent.Uri);
        static async Task SameTextAsync<T>(Task<T> before, Task<T> after) =>
            Assert.Equal(SessionComparison.Text(await before), SessionComparison.Text(await after));

        var clock = Stopwatch.StartNew();
        var setup = SameAsync(request => Question(request) == Info ? null : new LoopbackApiAnswer(200, Document), others: false);
        await Task.WhenAll(setup,
            SameTextAsync(reference.VersionAsync(silent.Uri), probe.VersionAsync(silent.Uri)),
            SameTextAsync(reference.NameAsync(silent.Uri), probe.NameAsync(silent.Uri)),
            SameTextAsync(discoveryReference.ProbeAsync(CancellationToken.None), discovery.ProbeAsync(CancellationToken.None)),
            SameTextAsync(ServerBrandingReference.FetchAsync(silent.Uri), ServerBranding.FetchAsync(silent.Uri)));

        Assert.True(clock.Elapsed > TimeSpan.FromSeconds(5), $"{clock.Elapsed}");
        Assert.Contains("contract=Timeout", await setup);
    }

    /// <summary>An address without a scheme is tried with TLS first, and one that speaks none is asked again without.</summary>
    [Fact]
    public async Task AnAddressWithoutAnyServerIsLeftAsBefore()
    {
        Uri gone;
        using (var server = LoopbackApiServer.InOrder()) gone = server.Uri;
        using var silo = LoopbackApiServer.Of(_ => Task.FromResult<LoopbackApiAnswer?>(Document));
        foreach (var candidates in new IReadOnlyList<Uri>[] { [gone], [gone, silo.Uri], ServerSetupAddress.Candidates(silo.Uri.Authority + "/x") })
        {
            var (before, after) = (new List<string>(), new List<string>());
            using var reference = new ServerSetupProbeReference(before.Add);
            using var probe = new ServerSetupProbe(after.Add);
            Assert.Equal(await reference.ProbeAsync(candidates), await probe.ProbeAsync(candidates));
            Assert.Equal(before, after);
            Assert.Contains("contract=Connection", after[0]);
        }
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
