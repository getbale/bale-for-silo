using System.Net;
using Bale.Core.Connection;
using Microsoft.Kiota.Abstractions;

namespace Bale.Core.Tests;

public class SiloClientTests
{
    private const string AccountJson = """
        {"id":"u1","username":"fox","email":"","role":"user","permissions":[],"download_allowed":true,"password_change_required":false}
        """;

    private static SiloClient Create(StubHandler stub)
    {
        ServerAddress.TryParse("silo.example.com", out var server);
        return new SiloClient(server, new ClientIdentity("d", "Test Xbox", "xbox", "Bale"), stub);
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task ClosedProfileReopensOnlyAfterViewerGateAcceptsIt(bool pinProtected)
    {
        var stub = new StubHandler().Enqueue("""{"items":[]}""");
        using var client = Create(stub);
        var proof = pinProtected ? "fixture-proof" : null;
        client.RestoreSession("rt", "at", DateTimeOffset.MaxValue, "viewer", proof);

        var closed = Assert.IsType<SiloClient.ClosedProfile>(client.CloseProfileForSwitch());
        Assert.Null(client.ProfileId);
        Assert.Null(client.ProfileToken);
        Assert.False(closed.TryReopen());

        Assert.True(await closed.VerifyAsync(CancellationToken.None));
        Assert.Null(client.ProfileId);
        var request = Assert.Single(stub.Requests);
        Assert.Equal("/api/v2/user/libraries", request.RequestUri!.AbsolutePath);
        Assert.Equal("viewer", Assert.Single(request.Headers.GetValues("X-Profile-Id")));
        Assert.Equal(proof, request.Headers.TryGetValues("X-Profile-Token", out var values) ? Assert.Single(values) : null);

        Assert.True(closed.TryReopen());
        Assert.Equal("viewer", client.ProfileId);
        Assert.Equal(proof, client.ProfileToken);
        Assert.False(closed.TryReopen());
    }

    [Theory]
    [InlineData(HttpStatusCode.Forbidden)]
    [InlineData(HttpStatusCode.NotFound)]
    public async Task RefusedProfileReturnLeavesThePickerWithoutAnotherAttempt(HttpStatusCode status)
    {
        var stub = new StubHandler().Enqueue(status, """{"title":"Viewer refused"}""");
        using var client = Create(stub);
        client.RestoreSession("rt", "at", DateTimeOffset.MaxValue, "viewer", "fixture-proof");
        var closed = Assert.IsType<SiloClient.ClosedProfile>(client.CloseProfileForSwitch());

        var error = await Assert.ThrowsAnyAsync<ApiException>(() => closed.VerifyAsync(CancellationToken.None));
        Assert.Equal((int)status, error.ResponseStatusCode);
        Assert.False(await closed.VerifyAsync(CancellationToken.None));
        Assert.False(closed.TryReopen());
        Assert.Null(client.ProfileId);
        Assert.Null(client.ProfileToken);
        Assert.Single(stub.Requests);
    }

    [Fact]
    public void PickerWithoutAnOpenViewerHasNoSwitchReturn()
    {
        using var client = Create(new StubHandler());
        client.RestoreSession("rt");

        Assert.Null(client.CloseProfileForSwitch());
    }

    [Fact]
    public async Task AccountReplacementInvalidatesTheClosedProfile()
    {
        var stub = new StubHandler();
        using var client = Create(stub);
        client.RestoreSession("rt", "at", DateTimeOffset.MaxValue, "viewer");
        var closed = Assert.IsType<SiloClient.ClosedProfile>(client.CloseProfileForSwitch());
        client.RestoreSession("next", "at", DateTimeOffset.MaxValue);

        Assert.False(await closed.VerifyAsync(CancellationToken.None));
        Assert.False(closed.TryReopen());
        Assert.Empty(stub.Requests);
    }

    [Fact]
    public async Task ANewSelectionWinsEvenAfterTheClosedProfileWasVerified()
    {
        using var client = Create(new StubHandler().Enqueue("""{"items":[]}"""));
        client.RestoreSession("rt", "at", DateTimeOffset.MaxValue, "viewer");
        var closed = Assert.IsType<SiloClient.ClosedProfile>(client.CloseProfileForSwitch());
        Assert.True(await closed.VerifyAsync(CancellationToken.None));

        client.UseProfile("other");
        Assert.False(closed.TryReopen());
        Assert.Equal("other", client.ProfileId);
        client.UseProfile(null);
        Assert.False(closed.TryReopen());
    }

    [Fact]
    public async Task ResumeRotatesRefreshTokenAndLoadsAccount()
    {
        var stub = new StubHandler()
            .Enqueue("""{"access_token":"at2","refresh_token":"rt2","expires_in":3600}""")
            .Enqueue(AccountJson);
        using var client = Create(stub);

        Assert.True(await client.ResumeAsync("rt1"));

        Assert.Equal("rt2", client.RefreshToken);
        Assert.Equal("fox", client.Account!.Username);
        Assert.Null(stub.Requests[0].Headers.Authorization);
        Assert.Equal("Bearer at2", stub.Requests[1].Headers.Authorization!.ToString());
    }

    [Fact]
    public async Task ResumeWithRevokedTokenReturnsFalse()
    {
        var stub = new StubHandler().Enqueue(HttpStatusCode.Unauthorized, """{"title":"Unauthorized","status":401}""");
        using var client = Create(stub);

        Assert.False(await client.ResumeAsync("revoked"));
        Assert.False(client.IsSignedIn);
    }

    [Fact]
    public async Task SignOutForgetsSessionEvenIfServerFails()
    {
        var stub = new StubHandler()
            .Enqueue("""{"access_token":"at","refresh_token":"rt","expires_in":3600}""")
            .Enqueue(AccountJson)
            .Enqueue(HttpStatusCode.InternalServerError, """{"title":"Oops","status":500}""");
        using var client = Create(stub);
        await client.ResumeAsync("rt");

        await client.SignOutAsync();

        Assert.False(client.IsSignedIn);
        Assert.Null(client.RefreshToken);
    }
}

public class SiloClientRefreshTests
{
    private sealed class ManualClock(DateTimeOffset start) : TimeProvider
    {
        public DateTimeOffset Now { get; set; } = start;

        public override DateTimeOffset GetUtcNow() => Now;
    }

    [Fact]
    public async Task RenewsAccessTokenShortlyBeforeItExpires()
    {
        var clock = new ManualClock(new DateTimeOffset(2026, 1, 1, 0, 0, 0, TimeSpan.Zero));
        var stub = new StubHandler()
            .Enqueue("""{"access_token":"at1","refresh_token":"rt1","expires_in":3600}""")
            .Enqueue("""{"id":"u1","username":"fox","email":"","role":"user","permissions":[],"download_allowed":true,"password_change_required":false}""")
            .Enqueue("""{"access_token":"at2","refresh_token":"rt2","expires_in":3600}""")
            .Enqueue("""{"profile_id":"","items":[]}""");
        ServerAddress.TryParse("silo.example.com", out var server);
        using var client = new SiloClient(server, new ClientIdentity("d", "x", "xbox", "Bale"), stub, clock);
        var rotations = 0;
        client.TokensRefreshed += (_, _) => rotations++;
        await client.ResumeAsync("rt0");
        rotations = 0;

        clock.Now = clock.Now.AddMinutes(59);
        await client.GetProfilesAsync();

        Assert.Equal("rt2", client.RefreshToken);
        Assert.Equal(1, rotations);
        Assert.EndsWith("/api/v2/auth/refresh", stub.Requests[2].RequestUri!.AbsolutePath);
        Assert.Null(stub.Requests[2].Headers.Authorization);
        Assert.Equal("Bearer at2", stub.Requests[3].Headers.Authorization!.ToString());
    }
}

public class NoContentAcceptTests
{
    [Fact]
    public async Task NoContentCallsAlsoAcceptJson()
    {
        var stub = new StubHandler().Enqueue(System.Net.HttpStatusCode.NoContent, "");
        ServerAddress.TryParse("silo.example.com", out var server);
        using var client = new SiloClient(server, new ClientIdentity("d", "x", "xbox", "Bale"), stub);

        await client.Api.Api.V2.Watchlist["movie-1"].DeleteAsync();

        var accept = stub.Requests.Single().Headers.Accept.Select(value => value.MediaType).ToList();
        Assert.Contains("application/problem+json", accept);
        Assert.Contains("application/json", accept);
    }
}
