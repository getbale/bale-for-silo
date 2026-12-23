using System.Net;
using Bale.Core.Auth;
using Bale.Core.Connection;
using Microsoft.Kiota.Abstractions;

namespace Bale.Core.Tests;

public class SessionRestoreTests
{
    /// <summary>A server that is gone before it answers.</summary>
    private static LoopbackApiServer Offline() => LoopbackApiServer.Of(_ => Task.FromResult<LoopbackApiAnswer?>(LoopbackApiAnswer.Lost));

    private static SiloClient Create(LoopbackApiServer server) =>
        new(server.Uri, new ClientIdentity("d", "Test Xbox", "xbox", "Bale"));

    [Theory]
    [InlineData(null)]
    [InlineData(-60)]
    [InlineData(60)]
    public void SavedTokensEnterTheAppWithoutCheckingTheNetworkOrTheirExpiry(int? minutesUntilExpiry)
    {
        using var offline = Offline();
        using var client = Create(offline);
        DateTimeOffset? expiresAt = minutesUntilExpiry is { } minutes ? DateTimeOffset.UtcNow.AddMinutes(minutes) : null;

        client.RestoreSession("rt", "at", expiresAt, "p", "proof");

        Assert.True(client.IsSignedIn);
        Assert.Equal("at", client.AccessToken);
        Assert.Equal("rt", client.RefreshToken);
        Assert.Equal("p", client.ProfileId);
        Assert.Equal("proof", client.ProfileToken);
        Assert.Empty(offline.Requests);
    }

    [Fact]
    public async Task RestoreIsLocalAndTheFirstRequestUsesSavedTokensAndPinProof()
    {
        using var server = LoopbackApiServer.InOrder("""{"id":"u"}""");
        using var client = Create(server);
        client.RestoreSession("rt", "at", DateTimeOffset.UtcNow.AddHours(1), "p", "proof");

        Assert.Empty(server.Requests);
        Assert.True(client.IsSignedIn);
        // A profile-scoped read; the household profile list names no profile (Apple b5c73e3a).
        await client.GetAccountAsync();

        var request = Assert.Single(server.Requests);
        Assert.Equal("Bearer at", request.Headers["Authorization"]);
        Assert.Equal("p", request.Headers["X-Profile-Id"]);
        Assert.Equal("proof", request.Headers["X-Profile-Token"]);
    }

    [Fact]
    public async Task LegacyRefreshOnlySessionRefreshesOnItsFirstRequestNotOnRestore()
    {
        using var server = LoopbackApiServer.InOrder("""{"access_token":"at2","refresh_token":"rt2","expires_in":3600}""", """{"items":[]}""");
        using var client = Create(server);
        client.RestoreSession("rt");
        Assert.Empty(server.Requests);

        await client.GetProfilesAsync();

        Assert.Equal("rt2", client.RefreshToken);
        Assert.EndsWith("/api/v2/auth/refresh", server.Requests[0].Target);
        Assert.Equal("Bearer at2", server.Requests[1].Headers["Authorization"]);
    }

    [Theory]
    [InlineData(HttpStatusCode.BadRequest)]
    [InlineData(HttpStatusCode.Unauthorized)]
    [InlineData(HttpStatusCode.Forbidden)]
    public async Task RejectedRefreshClearsAllCredentialsAndReportsExpiryOnce(HttpStatusCode status)
    {
        using var server = LoopbackApiServer.InOrder(new LoopbackApiAnswer((int)status, """{"title":"Unauthorized"}"""));
        using var client = Create(server);
        client.RestoreSession("rt", "at", DateTimeOffset.UtcNow.AddMinutes(-1), "p", "proof");
        var expired = 0;
        client.SessionExpired += (_, _) =>
        {
            Assert.False(client.IsSignedIn);
            Assert.Null(client.ProfileToken);
            expired++;
        };

        await Assert.ThrowsAnyAsync<ApiException>(() => client.GetProfilesAsync());
        await Assert.ThrowsAnyAsync<ApiException>(() => client.GetProfilesAsync());

        Assert.Equal(1, expired);
        Assert.Single(server.Requests);
        Assert.Null(client.AccessToken);
        Assert.Null(client.RefreshToken);
        Assert.Null(client.ProfileId);
    }

    [Theory]
    [InlineData(HttpStatusCode.InternalServerError)]
    [InlineData(HttpStatusCode.BadGateway)]
    public async Task TransientRefreshErrorsKeepTheSession(HttpStatusCode status)
    {
        using var server = LoopbackApiServer.InOrder(new LoopbackApiAnswer((int)status, """{"title":"Unavailable"}"""));
        using var client = Create(server);
        client.RestoreSession("rt");
        var expired = 0;
        client.SessionExpired += (_, _) => expired++;

        await Assert.ThrowsAnyAsync<ApiException>(() => client.GetProfilesAsync());

        Assert.Equal("rt", client.RefreshToken);
        Assert.True(client.IsSignedIn);
        Assert.Equal(0, expired);
    }

    [Fact]
    public async Task OfflineRefreshKeepsCredentialsForRetry()
    {
        using var offline = Offline();
        using var client = Create(offline);
        client.RestoreSession("rt", "at", DateTimeOffset.UtcNow.AddMinutes(-1), "p", "proof");
        var expired = false;
        client.SessionExpired += (_, _) => expired = true;

        await Assert.ThrowsAsync<HttpRequestException>(() => client.GetProfilesAsync());

        Assert.False(expired);
        Assert.Equal("rt", client.RefreshToken);
        Assert.Equal("at", client.AccessToken);
        Assert.Equal("proof", client.ProfileToken);
    }

    [Fact]
    public async Task SessionCanPairAgainAfterExpiry()
    {
        using var server = LoopbackApiServer.InOrder(new(401, """{"title":"Unauthorized","status":401}"""), """{"state":"available"}""", """{"items":[]}""");
        using var client = Create(server);
        client.RestoreSession("rt");
        await Assert.ThrowsAnyAsync<ApiException>(() => client.GetProfilesAsync());

        await client.DeviceLogin.GetCapabilityAsync();
        Assert.False(server.Requests[1].Headers.ContainsKey("Authorization"));
        client.SignIn(new TokenPair { AccessToken = "new-at", RefreshToken = "new-rt", ExpiresIn = 3600 });
        await client.GetProfilesAsync();
        Assert.Equal("Bearer new-at", server.Requests[2].Headers["Authorization"]);
    }

    [Fact]
    public async Task ClearingSelectionAlsoClearsThePreviousPinProof()
    {
        using var server = LoopbackApiServer.InOrder("""{"items":[]}""");
        using var client = Create(server);
        client.RestoreSession("rt", "at", DateTimeOffset.UtcNow.AddHours(1), "p", "proof");

        client.UseProfile(null);
        await client.GetProfilesAsync();

        Assert.Null(client.ProfileId);
        Assert.Null(client.ProfileToken);
        Assert.False(server.Requests[0].Headers.ContainsKey("X-Profile-Token"));
    }

    [Fact]
    public async Task SignOutWhileOfflineStillForgetsTokens()
    {
        using var offline = Offline();
        using var client = Create(offline);
        client.RestoreSession("rt", "at", DateTimeOffset.UtcNow.AddHours(1), "p", "proof");

        await client.SignOutAsync();

        Assert.False(client.IsSignedIn);
        Assert.Null(client.ProfileToken);
    }
}
