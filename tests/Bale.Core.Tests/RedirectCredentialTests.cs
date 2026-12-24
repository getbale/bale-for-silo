using System.Net;
using System.Net.Sockets;
using System.Text;
using Bale.Core.Auth;
using Bale.Core.Connection;
using Bale.Core.Tests.Reference;

namespace Bale.Core.Tests;

/// <summary>A redirect that leaves the Silo server must not take the login, profile or device details with it.</summary>
public class RedirectCredentialTests
{
    private static readonly TimeSpan WaitLimit = TimeSpan.FromSeconds(10);
    private static readonly ClientIdentity Identity = new("device-id", "device-name", "xbox", "Bale");
    private static readonly string[] Private = ["Authorization", "X-Profile-Id", "X-Profile-Token", "X-Silo-Device-Id", "X-Silo-Device-Name"];

    private static SiloConnection Connect(ScriptedServer server, Action? refreshed = null) => new(server.Uri, Identity,
        _ => Task.FromResult<RequestCredentials?>(new("access", "profile", "profile-token")),
        refreshRejected: (_, _) =>
        {
            refreshed?.Invoke();
            return Task.FromResult<RequestCredentials?>(new("access-2", "profile", "profile-token"));
        });

    [Theory]
    [InlineData(301)]
    [InlineData(302)]
    [InlineData(303)]
    [InlineData(307)]
    [InlineData(308)]
    public async Task ARedirectToAnotherServerCarriesNoPrivateHeaders(int status)
    {
        using var other = new ScriptedServer(_ => ScriptedServer.Ok);
        using var silo = new ScriptedServer(_ => ScriptedServer.Redirect(status, new Uri(other.Uri, "/file?token=t")));
        using var connection = Connect(silo);
        using var request = new HttpRequestMessage(HttpMethod.Get, new Uri(silo.Uri, "/api/v2/x"));
        request.Headers.TryAddWithoutValidation("X-Plan-Secret", "s");
        request.Headers.CacheControl = new() { NoStore = true };

        using var response = await connection.Http.SendAsync(request).WaitAsync(WaitLimit);

        Assert.Equal(HttpStatusCode.OK, response.StatusCode);
        Assert.All(Private, name => Assert.Contains(name, silo.Requests.Single().Headers.Keys, StringComparer.OrdinalIgnoreCase));
        var (target, headers, _) = other.Requests.Single();
        Assert.Equal("GET /file?token=t", target);
        Assert.Empty(headers.Keys.Intersect([.. Private, "X-Plan-Secret", "X-Silo-Client"], StringComparer.OrdinalIgnoreCase));
        Assert.Equal("no-store", headers["Cache-Control"]);
    }

    [Fact]
    public async Task ARejectionByAnotherServerNeitherRefreshesNorSendsTheLoginThere()
    {
        using var other = new ScriptedServer(_ => ScriptedServer.Status(401));
        using var silo = new ScriptedServer(_ => ScriptedServer.Redirect(307, new Uri(other.Uri, "/login")));
        var refreshes = 0;
        using var connection = Connect(silo, () => refreshes++);

        using var response = await connection.Http.GetAsync(new Uri(silo.Uri, "/api/v2/x")).WaitAsync(WaitLimit);

        Assert.Equal(HttpStatusCode.Unauthorized, response.StatusCode);
        Assert.Equal(0, refreshes);
        Assert.DoesNotContain("Authorization", other.Requests.Single().Headers.Keys, StringComparer.OrdinalIgnoreCase);
    }

    [Fact]
    public async Task ARedirectOnTheSameServerKeepsTheHeadersAndABodyOn307()
    {
        using var silo = new ScriptedServer(target => target.EndsWith("/new", StringComparison.Ordinal)
            ? ScriptedServer.Ok : "HTTP/1.1 307 X\r\nLocation: ../v2/new\r\nContent-Length: 0\r\n\r\n");
        using var connection = Connect(silo);

        using var response = await connection.Http.PostAsync(new Uri(silo.Uri, "/api/v2/old"), new StringContent("body")).WaitAsync(WaitLimit);

        Assert.Equal(HttpStatusCode.OK, response.StatusCode);
        var (target, headers, body) = silo.Requests.Last();
        Assert.Equal("POST /api/v2/new", target);
        Assert.Equal("body", body);
        Assert.All(Private, name => Assert.Contains(name, headers.Keys, StringComparer.OrdinalIgnoreCase));
    }

    [Fact]
    public async Task ARejectedLoginAfterARedirectOnTheSameServerRepeatsTheOriginalRequest()
    {
        using var silo = new ScriptedServer(target => target.StartsWith("POST", StringComparison.Ordinal)
            ? ScriptedServer.Redirect(303, new Uri("/done", UriKind.Relative)) : ScriptedServer.Status(401));
        using var connection = Connect(silo);

        using var response = await connection.Http.PostAsync(new Uri(silo.Uri, "/api/v2/x"), new StringContent("body")).WaitAsync(WaitLimit);

        Assert.Equal(["POST /api/v2/x", "GET /done", "POST /api/v2/x", "GET /done"], silo.Requests.Select(request => request.Target));
        Assert.Equal("body", silo.Requests.ElementAt(2).Body);
        Assert.Equal("Bearer access-2", silo.Requests.ElementAt(2).Headers["Authorization"]);
    }

    [Fact]
    public async Task ARedirectLoopEnds()
    {
        using var silo = new ScriptedServer(_ => ScriptedServer.Redirect(302, new Uri("/again", UriKind.Relative)));
        using var connection = Connect(silo);
        await Assert.ThrowsAsync<HttpRequestException>(() => connection.Http.GetAsync(new Uri(silo.Uri, "/a")).WaitAsync(WaitLimit));
        Assert.InRange(silo.Requests.Count, 2, 20);
    }

    [Fact]
    public async Task ARequestsBodyNeverLeavesTheServer()
    {
        using var other = new ScriptedServer(_ => ScriptedServer.Ok);
        using var silo = new ScriptedServer(_ => ScriptedServer.Redirect(307, new Uri(other.Uri, "/refresh")));
        using var connection = Connect(silo);
        await Assert.ThrowsAsync<HttpRequestException>(() =>
            connection.Http.PostAsync(new Uri(silo.Uri, "/api/v2/auth/refresh"), new StringContent("refresh-token")).WaitAsync(WaitLimit));
        Assert.Empty(other.Requests);
    }

    [Fact]
    public async Task APasswordIsNeverSentToARedirectsTarget()
    {
        using var other = new ScriptedServer(_ => ScriptedServer.Ok);
        using var silo = new ScriptedServer(_ => ScriptedServer.Redirect(307, new Uri(other.Uri, "/login")));
        using var signIn = new PasswordSignIn(silo.Uri, Identity);

        var result = await signIn.SubmitAsync("user", "password", new()).WaitAsync(WaitLimit);

        Assert.Null(result.Tokens);
        Assert.NotNull(result.Error);
        Assert.Empty(other.Requests);
    }

    [Theory]
    [InlineData("http://silo.test/a", "http://silo.test:80/b", true)]
    [InlineData("http://silo.test/a", "https://SILO.test/b", true)]
    [InlineData("https://silo.test/a", "http://silo.test/b", false)]
    [InlineData("http://silo.test:8090/a", "https://silo.test/b", false)]
    [InlineData("http://silo.test:8090/a", "http://silo.test:8091/b", false)]
    [InlineData("https://silo.test/a", "https://silo.test.evil.test/b", false)]
    [InlineData("https://silo.test/a", "https://silo.test@evil.test/b", false)]
    public void TheSameServerIsOneSchemeHostAndPortOrItsHttpsUpgrade(string from, string to, bool same) =>
        Assert.Equal(same, SameServerRedirectHandler.IsSameServer(new Uri(from), new Uri(to)));

    /// <summary>Answers each request from a script and keeps what it received.</summary>
    private sealed class ScriptedServer : IDisposable
    {
        public const string Ok = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\n{}";
        public static string Status(int status) => $"HTTP/1.1 {status} X\r\nContent-Length: 0\r\n\r\n";
        public static string Redirect(int status, Uri location) => $"HTTP/1.1 {status} X\r\nLocation: {location.OriginalString}\r\nContent-Length: 0\r\n\r\n";

        private readonly TcpListener _listener = new(IPAddress.Loopback, 0);
        private readonly Func<string, string> _answer;

        public ScriptedServer(Func<string, string> answer)
        {
            _answer = answer;
            _listener.Start();
            Uri = new Uri($"http://127.0.0.1:{((IPEndPoint)_listener.LocalEndpoint).Port}");
            _ = AcceptAsync();
        }

        public Uri Uri { get; }
        public System.Collections.Concurrent.ConcurrentQueue<(string Target, Dictionary<string, string> Headers, string Body)> Requests { get; } = new();
        public void Dispose() => _listener.Stop();

        private async Task AcceptAsync()
        {
            try { while (true) _ = ServeAsync(await _listener.AcceptTcpClientAsync()); }
            catch (Exception ex) when (ex is SocketException or ObjectDisposedException or InvalidOperationException) { }
        }

        private async Task ServeAsync(TcpClient client)
        {
            using var _ = client;
            try
            {
                using var reader = new StreamReader(client.GetStream(), Encoding.ASCII);
                while (await reader.ReadLineAsync() is { Length: > 0 } first)
                {
                    var headers = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
                    while (await reader.ReadLineAsync() is { Length: > 0 } line)
                        headers[line[..line.IndexOf(':')]] = line[(line.IndexOf(':') + 1)..].Trim();
                    var body = new char[headers.TryGetValue("Content-Length", out var length) ? int.Parse(length) : 0];
                    if (body.Length > 0) await reader.ReadBlockAsync(body); // An empty read would wait for the next request.
                    var target = first[..first.LastIndexOf(' ')];
                    Requests.Enqueue((target, headers, new string(body)));
                    await client.GetStream().WriteAsync(Encoding.ASCII.GetBytes(_answer(target)));
                }
            }
            catch (IOException) { }
        }
    }
}
