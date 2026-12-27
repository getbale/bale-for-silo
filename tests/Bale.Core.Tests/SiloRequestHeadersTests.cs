using System.Net;
using Bale.Core.Connection;
using Bale.Core.Tests.Reference;

namespace Bale.Core.Tests;

/// <summary>The plain list of a request's headers against what the generated client's handlers put on a request.</summary>
public class SiloRequestHeadersTests
{
    private static readonly Uri Server = new("https://media.example.com/silo/api/v2/profiles");
    private static readonly RequestCredentials Renewed = new("renewed", "viewer", "new-proof");

    private static readonly ClientIdentity[] Identities =
    [
        new("device", "Test Xbox", "xbox", "Bale"),
        new("device", " Sofía\u2019s  Xbox \u2603", "xbox", "Bale", "0.2.1", "9032", "debug", "tv", "Xbox Series X"),
        new("", " ", "\t", "", " ", "", "\t"),
        new("a\nb", "c\r\nX-Other: d", "xbox", "Bale", "1\r", "2", "\n"),
    ];

    private static readonly RequestCredentials?[] Logins =
    [
        null, new(""), new("bearer"), new("bearer", "viewer", "proof"), new("bearer", " ", ""), new("bearer", null, "proof"),
    ];

    private static readonly ActingProfile?[] Options =
    [
        null, new(), new("primary", "primary-proof"), new("primary"), new(" ", "\t"), new(isCurrent: () => true), ActingProfile.AccountKeepingProof(),
    ];

    private static IEnumerable<(ClientIdentity Identity, RequestCredentials? Login, ActingProfile? Option)> Requests =>
        from identity in Identities from login in Logins from option in Options select (identity, login, option);

    /// <summary>What the generated client sent, with Bale's own name in place of its library's.</summary>
    private static IEnumerable<KeyValuePair<string, string>> Named(IEnumerable<KeyValuePair<string, string>> sent, ClientIdentity identity) =>
        sent.Select(header => header.Key == "User-Agent" ? new("User-Agent", SiloRequestHeaders.UserAgent(identity)) : header);

    [Theory]
    [InlineData("Bale", "0.2.9032", "Xbox One S", "sideload", "Bale/0.2.9032 (Xbox One S; sideload)")]
    [InlineData("Bale", "0.2.9032", null, "release", "Bale/0.2.9032 (xbox; release)")]
    [InlineData("Bale", null, null, null, "Bale (xbox)")]
    [InlineData("Ba le\r\nX-Other: d", "1\r\n2 (x)", "a(b)\\c;d\n\u2603", " ", "BaleX-Otherd/12x (abcd)")]
    [InlineData("\u2603", "\u2603", "\u2603", "\t", "Bale")]
    public void TheUserAgentNamesTheAppAndTheConsoleButNotItsOwner(string app, string? version, string? model, string? channel, string expected)
    {
        var identity = new ClientIdentity("id-of-this-console", "Living room of Sofia", "xbox", app, version, "9032", channel, "tv", model);
        Assert.Equal(expected, SiloRequestHeaders.UserAgent(identity));
    }

    [Fact]
    public async Task ThePlainListIsWhatTheGeneratedClientSendsWithoutALogin()
    {
        foreach (var identity in Identities)
        {
            var expected = await SiloRequestHandlerReference.CaptureAsync(identity, _ => Task.FromResult<RequestCredentials?>(null), Server, null);
            Assert.Equal(Named(expected, identity), SiloRequestHeaders.All(identity));
        }
    }

    [Theory]
    [InlineData("/api/v2/profiles")]
    [InlineData("/silo/api/v2/auth/refresh")]
    [InlineData("/silo/api/v2/auth/device/poll")]
    [InlineData("/api/v2/auth/login")]
    public async Task AClientHandsOutWhatItWouldSendToAnAddress(string path)
    {
        foreach (var identity in Identities)
        foreach (var login in Logins)
        {
            using var client = new SiloClient(Server, identity);
            if (login is not null) client.RestoreSession("refresh", login.AccessToken, DateTimeOffset.MaxValue, login.ProfileId, login.ProfileToken);
            // RestoreSession keeps no proof without a profile.
            var held = login is { ProfileId: null } ? login with { ProfileToken = null } : login;
            foreach (var (option, before) in new (ProfileRequestOption?, ActingProfile?)[]
            {
                (null, null), (ProfileRequestOption.AccountKeepingProof(), ActingProfile.AccountKeepingProof()),
                (client.CaptureProfileScope("viewer"), new(held?.ProfileId, held?.ProfileToken)),
            })
            {
                var expected = await SiloRequestHandlerReference.CaptureAsync(identity, _ => Task.FromResult(held), new Uri(Server, path), before);
                Assert.Equal(Named(expected, identity), await client.CaptureHeadersAsync(new Uri(Server, path), option, null, default));
            }
        }
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task TheHandlerSendsWhatItAlwaysSent(bool rejected)
    {
        foreach (var (identity, login, option) in Requests)
        {
            var today = new Wire(rejected);
            var now = new Wire(rejected);
            Func<CancellationToken, Task<RequestCredentials?>> credentials = _ => Task.FromResult(login);
            Func<string, CancellationToken, Task<RequestCredentials?>> renew = (_, _) => Task.FromResult<RequestCredentials?>(Renewed);
            await SendAsync(new SiloRequestHandlerReference(identity, credentials, today, renew), option);
            await SendAsync(new SiloRequestHandler(identity, credentials, now, renew), option);
            Assert.Equal(rejected && login is { AccessToken.Length: > 0 } ? 2 : 1, now.Sent.Count);
            Assert.Equal(today.Sent, now.Sent);
        }
    }

    private static async Task SendAsync(HttpMessageHandler handler, ActingProfile? option)
    {
        using var invoker = new HttpMessageInvoker(handler);
        using var request = new HttpRequestMessage(HttpMethod.Post, Server) { Content = new StringContent("{}") };
        if (option is not null) ActingProfileOption.Set(request, option);
        using var _ = await invoker.SendAsync(request, default);
    }

    /// <summary>Notes each request as it leaves, headers in their order. The first is refused with a 401 when asked to.</summary>
    private sealed class Wire(bool rejectFirst = false) : HttpMessageHandler
    {
        public List<string> Sent { get; } = new();

        protected override async Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken cancellationToken)
        {
            var headers = request.Headers.NonValidated.Select(header => $"{header.Key}: {header.Value}\n");
            Sent.Add($"{request.Method} {request.RequestUri}\n{string.Concat(headers)}\n{await request.Content!.ReadAsStringAsync(cancellationToken)}");
            return new HttpResponseMessage(rejectFirst && Sent.Count == 1 ? HttpStatusCode.Unauthorized : HttpStatusCode.OK) { RequestMessage = request };
        }
    }
}
