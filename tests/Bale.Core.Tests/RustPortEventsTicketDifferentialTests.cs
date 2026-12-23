using Bale.Core.Browse;
using Bale.Core.Connection;
using Bale.Core.Tests.Reference;

namespace Bale.Core.Tests;

/// <summary>
/// The ticket of Home's events socket as Rust asks for it (native/bale-core/src/events_ticket.rs) against the C# mint, over
/// a server on this machine: the same words for every answer, and never a second request for the same login.
/// </summary>
public class RustPortEventsTicketDifferentialTests
{
    private const string Route = "/api/v2/events/ws-ticket";
    private const string Refresh = "/api/v2/auth/refresh";
    private const string Profile = "profile-1";
    private const string Ticket = """{"ticket":"t-1","expires_in":30,"max_connection_seconds":300,"protocol":"silo.events.v2"}""";
    private const string Renewed = """{"access_token":"new","refresh_token":"next","expires_in":3600}""";

    private static readonly Func<SiloClient, CancellationToken, Task<HomeEventsMint>>[] Mints =
    [
        (client, cancellationToken) => HomeEventsMintReference.MintAsync(client, Profile, cancellationToken),
        (client, cancellationToken) => new SiloHomeEventsTransport(client, Profile).MintAsync(cancellationToken),
    ];

    private static SiloClient Client(LoopbackApiServer server)
    {
        var client = new SiloClient(server.Uri, new ClientIdentity("d", "Test Xbox", "xbox", "Bale"));
        client.RestoreSession("refresh-token", "access-token", DateTimeOffset.UtcNow.AddHours(1), Profile, "pin-proof");
        return client;
    }

    /// <summary>What C# and Rust make of a server of their own, which each asks for a ticket <paramref name="asks"/> times.</summary>
    private static async Task<(HomeEventsMint Old, HomeEventsMint Now)> MintsAsync(Func<LoopbackApiServer> serve, int asks = 1)
    {
        var mints = new List<HomeEventsMint>();
        foreach (var mint in Mints)
        {
            using var server = serve();
            using var client = Client(server);
            mints.Add(await mint(client, CancellationToken.None));
            var requests = server.Requests.Where(request => request.Path == Route).ToArray();
            Assert.Equal(asks, requests.Length);
            Assert.All(requests, request => Assert.Equal(("POST", ""), (request.Method, request.Body)));
        }
        return (mints[0], mints[1]);
    }

    [Theory]
    [InlineData(200, Ticket)]
    [InlineData(200, Ticket, "5")]
    [InlineData(200, """{"ticket":"t-1","expires_in":null,"new":[1]}""")]
    [InlineData(200, "{}")]
    [InlineData(200, "null")]
    [InlineData(200, "")]
    [InlineData(200, "", "5")]
    [InlineData(200, "<html>")]
    [InlineData(429, "{}", "5")]
    [InlineData(429, "{}", " 30 ")]
    [InlineData(503, """{"title":"Unavailable"}""", "0")]
    [InlineData(503, "{}")]
    [InlineData(503, "{}", "soon")]
    [InlineData(503, "{}", "-5")]
    [InlineData(503, "{}", "9223372036854775807")]
    [InlineData(503, "{}", "9223372036854775808")]
    [InlineData(504, "<html>")]
    [InlineData(500, "{}")]
    [InlineData(403, """{"title":"Forbidden"}""")]
    [InlineData(404, "")]
    public async Task EveryAnswerIsTheSameMintAfterOneRequest(int status, string body, string? retryAfter = null)
    {
        var (old, now) = await MintsAsync(() => new LoopbackApiServer(_ => (status, body))
        {
            Headers = _ => retryAfter is null ? [] : [$"Retry-After: {retryAfter}"],
        });
        Assert.Equal(old, now);
    }

    [Theory]
    [InlineData(90)]
    [InlineData(-3600)]
    public async Task ADateIsAWaitFromNow(int seconds)
    {
        var at = DateTimeOffset.UtcNow.AddSeconds(seconds);
        var (old, now) = await MintsAsync(() => new LoopbackApiServer(_ => (429, "{}")) { Headers = _ => [$"Retry-After: {at:r}"] });
        Assert.Equal((429, 429), (old.Status, now.Status));
        long most = Math.Max(0, seconds * 1000);
        Assert.All([old, now], mint => Assert.InRange(mint.RetryAfterMs!.Value, Math.Max(0, most - 60_000), most));
        Assert.InRange(old.RetryAfterMs!.Value - now.RetryAfterMs!.Value, 0, 30_000);
    }

    [Fact]
    public async Task ALostConnectionIsNoAnswerAndIsNotAskedAgain()
    {
        var (old, now) = await MintsAsync(() => new LoopbackApiServer(_ => (200, Ticket)) { Drops = _ => true });
        Assert.Equal((new HomeEventsMint(null), new HomeEventsMint(null)), (old, now));
    }

    [Fact]
    public async Task ARefusedLoginIsRenewedOnce()
    {
        var bearers = new List<string?>();
        LoopbackApiServer Server(string accepted) => new(request =>
        {
            if (request.Path == Refresh) return (200, Renewed);
            lock (bearers) bearers.Add(request.Bearer);
            return request.Bearer == accepted ? (200, Ticket) : (401, "{}");
        });
        var (old, now) = await MintsAsync(() => Server("new"), asks: 2);
        Assert.Equal(new HomeEventsMint(new("t-1", 30, 300, "silo.events.v2"), 200), now);
        Assert.Equal(old, now);
        Assert.Equal(["access-token", "new", "access-token", "new"], bearers);

        (old, now) = await MintsAsync(() => Server("none"), asks: 2);
        Assert.Equal((new HomeEventsMint(null, 401), new HomeEventsMint(null, 401)), (old, now));
    }

    [Fact]
    public async Task ALoginThatIsNotRenewedGivesNoTicket()
    {
        var (old, now) = await MintsAsync(() => new LoopbackApiServer(_ => (401, "{}")));
        Assert.Null(now.Ticket);
        Assert.Equal(old, now);
    }

    [Fact]
    public async Task AProfileSwitchedDuringTheRenewalGetsNoTicket()
    {
        foreach (var mint in Mints)
        {
            SiloClient? client = null;
            using var server = new LoopbackApiServer(request =>
            {
                if (request.Path != Refresh) return (401, "{}");
                client!.UseProfile("profile-2");
                return (200, Renewed);
            });
            using (client = Client(server))
                Assert.Equal(new HomeEventsMint(null), await mint(client, CancellationToken.None));
            Assert.Single(server.Requests, request => request.Path == Route);
        }
    }

    [Fact]
    public async Task ACancelledMintEndsAsCancelled()
    {
        foreach (var mint in Mints)
        {
            using var server = new LoopbackApiServer(_ => null);
            using var client = Client(server);
            using var cancel = new CancellationTokenSource(TimeSpan.FromMilliseconds(200));
            await Assert.ThrowsAnyAsync<OperationCanceledException>(() => mint(client, cancel.Token));
        }
    }

    [Fact]
    public void ATicketsTextDoesNotShowIt()
    {
        var mint = new HomeEventsMint(new("secret", 30, 300, "silo.events.v2"), 200);
        Assert.DoesNotContain("secret", mint.ToString());
        Assert.NotEqual(mint, mint with { Ticket = mint.Ticket! with { Ticket = "other" } });
    }
}
