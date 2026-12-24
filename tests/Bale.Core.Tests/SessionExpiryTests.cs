using System.Net;
using Bale.Core.Browse;
using Bale.Core.Connection;

namespace Bale.Core.Tests;

public class SessionExpiryTests
{
    private static readonly LoopbackApiAnswer Unauthorized = new(401, """{"title":"Unauthorized","status":401}""");
    private const string Refreshed = """{"access_token":"new-at","refresh_token":"new-rt","expires_in":3600}""";

    private static SiloClient Restore(LoopbackApiServer server)
    {
        var client = new SiloClient(server.Uri, new ClientIdentity("d", "Test Xbox", "xbox", "Bale"));
        client.RestoreSession("old-rt", "old-at", DateTimeOffset.UtcNow.AddHours(1), "p", "proof");
        return client;
    }

    [Theory]
    [InlineData("profiles")]
    [InlineData("account")]
    [InlineData("home")]
    [InlineData("search")]
    [InlineData("detail")]
    [InlineData("calendar")]
    public async Task ARejectedRefreshReportsExpiryFromEveryApiSurface(string surface)
    {
        using var server = Rejecting(rejectRefresh: true);
        using var client = Restore(server);
        var expired = 0;
        client.SessionExpired += (_, _) =>
        {
            Assert.False(client.IsSignedIn);
            Assert.Null(client.ProfileId);
            Assert.Null(client.ProfileToken);
            expired++;
        };

        await Assert.ThrowsAnyAsync<ApiException>(() => ReadAsync(client, surface));
        Assert.NotEqual("/api/v2/auth/refresh", server.Requests[0].Target);
        var profiles = server.Requests.Count(IsProfiles);
        await Assert.ThrowsAnyAsync<ApiException>(() => client.GetProfilesAsync());

        // Nothing is asked without a login, not even whether it can be renewed after all.
        Assert.Equal(profiles, server.Requests.Count(IsProfiles));
        Assert.Equal(1, expired);
        Assert.False(Assert.Single(server.Requests, IsRefresh).Headers.ContainsKey("Authorization"));

        static bool IsProfiles(LoopbackApiRequest request) => request.Path == "/api/v2/profiles";
    }

    [Theory]
    [InlineData(HttpStatusCode.BadRequest)]
    [InlineData(HttpStatusCode.Forbidden)]
    public async Task ARejectedRefreshInvalidatesTheSessionAfterABearer401(HttpStatusCode status)
    {
        using var server = LoopbackApiServer.InOrder(Unauthorized, new((int)status, """{"title":"Rejected refresh"}"""));
        using var client = Restore(server);
        var expired = 0;
        client.SessionExpired += (_, _) => expired++;

        await Assert.ThrowsAnyAsync<ApiException>(() => client.GetProfilesAsync());

        Assert.False(client.IsSignedIn);
        Assert.Equal(1, expired);
        Assert.Equal(2, server.Requests.Length);
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task AllFailuresWaitForOneRootNavigationBeforeReachingPageErrorHandlers(bool proactive)
    {
        var enteredNavigation = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        var finishNavigation = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        using var server = Rejecting(rejectRefresh: true);
        var navigations = 0;
        using var client = new SiloClient(server.Uri,
            new ClientIdentity("d", "Test Xbox", "xbox", "Bale"), onSessionExpired: _ =>
            {
                Interlocked.Increment(ref navigations);
                enteredNavigation.SetResult();
                return finishNavigation.Task;
            });
        client.RestoreSession("old-rt", "old-at", DateTimeOffset.UtcNow.AddHours(proactive ? -1 : 1));
        var requests = Enumerable.Range(0, 4).Select(_ => client.GetProfilesAsync()).ToList();
        await enteredNavigation.Task.WaitAsync(TimeSpan.FromSeconds(5));
        requests.Add(client.GetProfilesAsync()); // New callers during navigation must wait too.

        try
        {
            Assert.All(requests, request => Assert.False(request.IsCompleted));
            Assert.False(client.IsSignedIn);
        }
        finally
        {
            finishNavigation.SetResult();
        }
        foreach (var request in requests)
        {
            await Assert.ThrowsAnyAsync<ApiException>(() => request);
        }
        Assert.Equal(1, navigations);
        Assert.Equal(1, RefreshCount(server));
    }

    [Fact]
    public async Task ARejectedBearerRefreshesAndRetriesWithoutSigningOut()
    {
        using var server = LoopbackApiServer.InOrder(Unauthorized, Refreshed, """{"items":[]}""");
        using var client = Restore(server);
        var expired = false;
        client.SessionExpired += (_, _) => expired = true;

        await client.GetProfilesAsync();

        Assert.False(expired);
        Assert.Equal("new-rt", client.RefreshToken);
        Assert.Equal("Bearer old-at", server.Requests[0].Headers["Authorization"]);
        var retry = server.Requests[2];
        Assert.Equal(server.Requests[0].Target, retry.Target);
        Assert.Equal("Bearer new-at", retry.Headers["Authorization"]);
        // The household list stays account-only on the retry and keeps the PIN proof (Apple b5c73e3a).
        Assert.False(retry.Headers.ContainsKey("X-Profile-Id"));
        Assert.Equal("proof", retry.Headers["X-Profile-Token"]);
        Assert.Equal("d", retry.Headers["X-Silo-Device-Id"]);
    }

    [Fact]
    public async Task APostRetryPreservesItsBodyAndHeaders()
    {
        using var server = LoopbackApiServer.InOrder(Unauthorized, Refreshed, """{"valid":true,"profile_token":"new-proof"}""");
        using var client = Restore(server);

        Assert.True(await client.VerifyPinAsync("p", "1234"));

        Assert.Equal("POST", server.Requests[2].Method);
        Assert.Equal(server.Requests[0].Body, server.Requests[2].Body);
        Assert.Contains("1234", server.Requests[2].Body);
        Assert.Equal(server.Requests[0].Headers["Content-Type"], server.Requests[2].Headers["Content-Type"]);
        Assert.Equal("new-proof", client.ProfileToken);
    }

    [Theory]
    [InlineData(HttpStatusCode.InternalServerError)]
    [InlineData(HttpStatusCode.BadGateway)]
    public async Task ATransientRefreshFailureKeepsTheSession(HttpStatusCode status)
    {
        using var server = LoopbackApiServer.InOrder(Unauthorized, new((int)status, """{"title":"Unavailable"}"""));
        using var client = Restore(server);
        var expired = false;
        client.SessionExpired += (_, _) => expired = true;

        await Assert.ThrowsAnyAsync<ApiException>(() => client.GetProfilesAsync());

        Assert.False(expired);
        Assert.Equal("old-rt", client.RefreshToken);
        Assert.Equal("proof", client.ProfileToken);
        Assert.Equal(2, server.Requests.Length);
    }

    [Fact]
    public async Task ASecond401DoesNotLoopOrGuessThatTheRefreshTokenIsInvalid()
    {
        using var server = LoopbackApiServer.InOrder(Unauthorized, Refreshed, Unauthorized);
        using var client = Restore(server);
        var expired = false;
        client.SessionExpired += (_, _) => expired = true;

        await Assert.ThrowsAnyAsync<ApiException>(() => client.GetProfilesAsync());

        Assert.False(expired);
        Assert.Equal("new-rt", client.RefreshToken);
        Assert.Equal(3, server.Requests.Length);
    }

    [Fact]
    public async Task Concurrent401sShareOneRefresh()
    {
        using var server = Rejecting(rejectRefresh: false);
        using var client = Restore(server);

        await Task.WhenAll(client.GetProfilesAsync(), client.GetProfilesAsync());

        Assert.Equal(1, RefreshCount(server));
        Assert.Equal("new-rt", client.RefreshToken);
    }

    [Fact]
    public async Task SigningOutWhileARefreshIsInFlightCannotResurrectTheSession()
    {
        Action? duringRefresh = null;
        using var server = LoopbackApiServer.Of(request =>
        {
            var refresh = request.Path.EndsWith("/auth/refresh", StringComparison.Ordinal);
            if (refresh) duringRefresh!();
            return Task.FromResult<LoopbackApiAnswer?>(refresh ? Refreshed : Unauthorized);
        });
        using var signingOut = Restore(server);
        duringRefresh = signingOut.ForgetSession;
        var expired = false;
        signingOut.SessionExpired += (_, _) => expired = true;

        await Assert.ThrowsAnyAsync<ApiException>(() => signingOut.GetProfilesAsync());

        Assert.False(signingOut.IsSignedIn);
        Assert.Null(signingOut.ProfileToken);
        Assert.False(expired);
        Assert.Equal(2, server.Requests.Length);
    }

    [Fact]
    public async Task ADeviceCodeRequestDoesNotSpendOrReplaceTheSavedCredentials()
    {
        using var server = LoopbackApiServer.InOrder("""{"state":"available"}""");
        using var client = Restore(server);

        await client.DeviceLogin.GetCapabilityAsync();

        Assert.False(Assert.Single(server.Requests).Headers.ContainsKey("Authorization"));
        Assert.Equal("old-at", client.AccessToken);
        Assert.Equal("old-rt", client.RefreshToken);
        Assert.Equal("p", client.ProfileId);
        Assert.Equal("proof", client.ProfileToken);
    }

    private static Task ReadAsync(SiloClient client, string surface) => surface switch
    {
        "account" => client.GetAccountAsync(),
        "home" => client.Landing.HomeAsync(ArtworkWidths.Tv1080),
        "search" => client.Grids.SearchAsync("words", null, false, ArtworkWidths.Tv1080),
        "detail" => client.Detail.LoadAsync("item"),
        "calendar" => client.Calendar.LoadMonthAsync(new(2026, 10, 1), CalendarFilter.All, TimeZoneInfo.Utc, ArtworkWidths.Tv1080),
        _ => client.GetProfilesAsync(),
    };

    /// <summary>Rejects the old bearer, and the renewal too when asked to.</summary>
    private static LoopbackApiServer Rejecting(bool rejectRefresh) => LoopbackApiServer.Of(request => Task.FromResult<LoopbackApiAnswer?>(
        IsRefresh(request) ? rejectRefresh ? Unauthorized : Refreshed
            : request.Bearer == "old-at" ? Unauthorized : """{"items":[]}"""));

    private static bool IsRefresh(LoopbackApiRequest request) => request.Path.EndsWith("/auth/refresh", StringComparison.Ordinal);

    private static int RefreshCount(LoopbackApiServer server) => server.Requests.Count(IsRefresh);
}
