using System.Net;
using Bale.Core.Connection;
using Bale.Core.Detail;

namespace Bale.Core.Tests;

public class SiloClientTests
{
    private const string AccountJson = """
        {"id":"u1","username":"fox","email":"","role":"user","permissions":[],"download_allowed":true,"password_change_required":false}
        """;

    private static SiloClient Create(LoopbackApiServer server) =>
        new(server.Uri, new ClientIdentity("d", "Test Xbox", "xbox", "Bale"));

    [Fact]
    public void AProfileIsUsedWithTheProofOfItsPin()
    {
        using var server = LoopbackApiServer.InOrder();
        using var client = Create(server);
        client.RestoreSession("rt", "at", DateTimeOffset.MaxValue, "viewer", "viewer-proof");
        client.UseProfile("child", "proof");
        Assert.Equal(("child", "proof"), (client.ProfileId, client.ProfileToken));
        // Without one, the last profile's is not taken along.
        client.UseProfile("other");
        Assert.Equal(("other", null), (client.ProfileId, client.ProfileToken));
        Assert.Empty(server.Requests);
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task ClosedProfileReopensOnlyAfterViewerGateAcceptsIt(bool pinProtected)
    {
        using var server = LoopbackApiServer.InOrder("""{"items":[]}""");
        using var client = Create(server);
        var proof = pinProtected ? "fixture-proof" : null;
        client.RestoreSession("rt", "at", DateTimeOffset.MaxValue, "viewer", proof);

        var closed = Assert.IsType<SiloClient.ClosedProfile>(client.CloseProfileForSwitch());
        Assert.Equal("viewer", closed.ProfileId);
        Assert.Null(client.ProfileId);
        Assert.Null(client.ProfileToken);
        Assert.False(closed.TryReopen());

        Assert.True(await closed.VerifyAsync(CancellationToken.None));
        Assert.Null(client.ProfileId);
        var request = Assert.Single(server.Requests);
        Assert.Equal("/api/v2/user/libraries", request.Target);
        Assert.Equal("viewer", request.Headers["X-Profile-Id"]);
        Assert.Equal(proof, request.Headers.GetValueOrDefault("X-Profile-Token"));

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
        using var server = LoopbackApiServer.InOrder(new LoopbackApiAnswer((int)status, """{"title":"Viewer refused"}"""));
        using var client = Create(server);
        client.RestoreSession("rt", "at", DateTimeOffset.MaxValue, "viewer", "fixture-proof");
        var closed = Assert.IsType<SiloClient.ClosedProfile>(client.CloseProfileForSwitch());

        var error = await Assert.ThrowsAnyAsync<ApiException>(() => closed.VerifyAsync(CancellationToken.None));
        Assert.Equal((int)status, error.ResponseStatusCode);
        Assert.False(await closed.VerifyAsync(CancellationToken.None));
        Assert.False(closed.TryReopen());
        Assert.Null(client.ProfileId);
        Assert.Null(client.ProfileToken);
        Assert.Single(server.Requests);
    }

    [Fact]
    public void PickerWithoutAnOpenViewerHasNoSwitchReturn()
    {
        using var server = LoopbackApiServer.InOrder();
        using var client = Create(server);
        client.RestoreSession("rt");

        Assert.Null(client.CloseProfileForSwitch());
    }

    [Fact]
    public async Task AccountReplacementInvalidatesTheClosedProfile()
    {
        using var server = LoopbackApiServer.InOrder();
        using var client = Create(server);
        client.RestoreSession("rt", "at", DateTimeOffset.MaxValue, "viewer");
        var closed = Assert.IsType<SiloClient.ClosedProfile>(client.CloseProfileForSwitch());
        client.RestoreSession("next", "at", DateTimeOffset.MaxValue);

        Assert.False(await closed.VerifyAsync(CancellationToken.None));
        Assert.False(closed.TryReopen());
        Assert.Empty(server.Requests);
    }

    [Fact]
    public async Task ANewSelectionWinsEvenAfterTheClosedProfileWasVerified()
    {
        using var server = LoopbackApiServer.InOrder("""{"items":[]}""");
        using var client = Create(server);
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
        using var server = LoopbackApiServer.InOrder("""{"access_token":"at2","refresh_token":"rt2","expires_in":3600}""", AccountJson);
        using var client = Create(server);

        Assert.True(await client.ResumeAsync("rt1"));

        Assert.Equal("rt2", client.RefreshToken);
        Assert.Equal("fox", client.Account!.Username);
        Assert.False(server.Requests[0].Headers.ContainsKey("Authorization"));
        Assert.Equal("Bearer at2", server.Requests[1].Headers["Authorization"]);
    }

    [Fact]
    public async Task ResumeWithRevokedTokenReturnsFalse()
    {
        using var server = LoopbackApiServer.InOrder(new LoopbackApiAnswer(401, """{"title":"Unauthorized","status":401}"""));
        using var client = Create(server);

        Assert.False(await client.ResumeAsync("revoked"));
        Assert.False(client.IsSignedIn);
    }

    [Fact]
    public async Task SignOutForgetsSessionEvenIfServerFails()
    {
        using var server = LoopbackApiServer.InOrder("""{"access_token":"at","refresh_token":"rt","expires_in":3600}""", AccountJson,
            new(500, """{"title":"Oops","status":500}"""));
        using var client = Create(server);
        await client.ResumeAsync("rt");

        await client.SignOutAsync();

        Assert.False(client.IsSignedIn);
        Assert.Null(client.RefreshToken);
        Assert.Equal("POST /api/v2/auth/logout", $"{server.Requests[2].Method} {server.Requests[2].Target}");
    }

    /// <summary>The page signs out in an event handler, so what this let through ended the app.</summary>
    [Theory]
    [InlineData(200)]
    [InlineData(401)]
    [InlineData(403)]
    [InlineData(500)]
    [InlineData(502)]
    public async Task SignOutForgetsSessionWhenAProxyAnswersWithAPageOfItsOwn(int status)
    {
        using var server = LoopbackApiServer.InOrder("""{"access_token":"at","refresh_token":"rt","expires_in":3600}""", AccountJson,
            new(status, "<html>", "text/html"));
        using var client = Create(server);
        await client.ResumeAsync("rt");

        await client.SignOutAsync();

        Assert.False(client.IsSignedIn);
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
        using var server = LoopbackApiServer.InOrder(
            """{"access_token":"at1","refresh_token":"rt1","expires_in":3600}""",
            """{"id":"u1","username":"fox","email":"","role":"user","permissions":[],"download_allowed":true,"password_change_required":false}""",
            """{"access_token":"at2","refresh_token":"rt2","expires_in":3600}""",
            """{"profile_id":"","items":[]}""");
        using var client = new SiloClient(server.Uri, new ClientIdentity("d", "x", "xbox", "Bale"), time: clock);
        var rotations = 0;
        client.TokensRefreshed += (_, _) => rotations++;
        await client.ResumeAsync("rt0");
        rotations = 0;

        clock.Now = clock.Now.AddMinutes(59);
        await client.GetProfilesAsync();

        Assert.Equal("rt2", client.RefreshToken);
        Assert.Equal(1, rotations);
        Assert.EndsWith("/api/v2/auth/refresh", server.Requests[2].Target);
        Assert.False(server.Requests[2].Headers.ContainsKey("Authorization"));
        Assert.Equal("Bearer at2", server.Requests[3].Headers["Authorization"]);
    }
}

public class NoContentAcceptTests
{
    /// <summary>Silo refuses with 406 a request that takes nothing but a problem document.</summary>
    [Fact]
    public async Task NoContentCallsAlsoAcceptJson()
    {
        using var server = LoopbackApiServer.InOrder(new LoopbackApiAnswer(204));
        using var client = new SiloClient(server.Uri, new ClientIdentity("d", "x", "xbox", "Bale"));

        await client.Detail.SaveTrackChoiceAsync("movie-1", PlaybackSelectorKind.Audio, null);

        var request = Assert.Single(server.Requests);
        Assert.Equal(("DELETE", "/api/v2/audio-prefs/movie-1", "application/json"), (request.Method, request.Target, request.Headers["Accept"]));
    }
}
