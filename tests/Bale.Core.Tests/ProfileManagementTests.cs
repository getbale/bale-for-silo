using System.Net;
using System.Text.Json;
using Bale.Core.Auth;
using Bale.Core.Connection;
using Bale.Core.Profiles;
using Problem = Bale.Core.Api.Models.Problem;

namespace Bale.Core.Tests;

public class ProfileManagementTests
{
    private static readonly Profile Primary = new() { Id = "primary", Name = "Parent", IsPrimary = true, HasPin = true };
    private const string Stale = """{"type":"https://siloserver.org/docs/api/v2/problems/profile_verification_required","title":"Verify profile","status":403,"detail":"Verify again"}""";
    private const string Saved = """{"id":"child","name":"Kids","has_pin":false,"is_child":true}""";

    private static SiloClient Create(LoopbackApiServer server)
    {
        var client = new SiloClient(server.Uri, new ClientIdentity("d", "Test Xbox", "xbox", "Bale"));
        client.RestoreSession("refresh", "access", DateTimeOffset.UtcNow.AddHours(1), "viewer", "viewer-proof");
        return client;
    }

    [Fact]
    public void ManageGateRequiresAPrimaryNotAnAdminAccount()
    {
        var session = new HouseholdManagementSession((_, _, _) => Task.FromResult<string?>(null), () => 1);
        var gate = new ProfileManagementGate(session);
        Assert.False(ProfileManagementGate.CanManage([new Profile { Id = "a" }, new Profile { Id = "b" }]));
        Assert.Equal(ProfileManagementAction.None, gate.Request([]));
        Assert.True(ProfileManagementGate.CanManage([new Profile { Id = "only" }]));
        Assert.Equal(ProfileManagementAction.EnterPin, gate.Request([Primary], add: true));
        Assert.False(gate.IsManaging);
        Assert.Equal(ProfileManagementAction.None, gate.CompletePin(" "));
        Assert.Equal(ProfileManagementAction.Create, gate.CompletePin("proof"));
        Assert.True(gate.IsManaging);
        Assert.Equal(ProfileManagementAction.Create, gate.Request([Primary], add: true));
        gate.Done();
        Assert.False(session.IsActive);
        Assert.False(ProfileManagementGate.CanDelete(Primary));
        Assert.True(ProfileManagementGate.CanDelete(new Profile { Id = "child" }));
    }

    [Fact]
    public void CancelledGateDoesNotStartManageModeOrRememberAPendingAdd()
    {
        var session = new HouseholdManagementSession((_, _, _) => Task.FromResult<string?>(null), () => 1);
        var gate = new ProfileManagementGate(session);
        gate.Request([Primary], add: true);
        gate.CancelPin();
        Assert.Equal(ProfileManagementAction.None, gate.CompletePin("late"));
        gate.Request([Primary]);
        Assert.Equal(ProfileManagementAction.Manage, gate.CompletePin("proof"));
    }

    [Fact]
    public void UnlockedPrimaryEntersWithoutSelectingIt()
    {
        var session = new HouseholdManagementSession((_, _, _) => Task.FromResult<string?>(null), () => 1);
        var gate = new ProfileManagementGate(session);
        Assert.Equal(ProfileManagementAction.Manage, gate.Request([new Profile { Id = "only" }]));
        Assert.True(gate.IsManaging);
        Assert.Throws<InvalidOperationException>(() => session.Begin(Primary, null));
    }

    [Fact]
    public async Task ManagerHeadersReplaceTheViewerButNeverChangeItsSelection()
    {
        using var server = LoopbackApiServer.InOrder(new(201, Saved), Saved, """{"items":[]}""");
        using var client = Create(server);
        client.Profiles.Management.Begin(Primary, "manager-proof");
        await client.Profiles.CreateAsync(new ProfileForm { Name = "Kids" }.BuildCreate());
        await client.Profiles.UpdateAsync("child", new ProfileForm(new Profile { Id = "child", Name = "Kids" }).BuildUpdate());
        await client.GetProfilesAsync();
        Assert.Equal("primary", server.Requests[0].Headers["X-Profile-Id"]);
        Assert.Equal("manager-proof", server.Requests[1].Headers["X-Profile-Token"]);
        Assert.Equal("PATCH", server.Requests[1].Method);
        // Apple b5c73e3a: the account's list names no profile but keeps the viewer's PIN proof.
        Assert.False(server.Requests[2].Headers.ContainsKey("X-Profile-Id"));
        Assert.Equal("viewer-proof", server.Requests[2].Headers["X-Profile-Token"]);
        Assert.Equal("viewer", client.ProfileId);
        Assert.Equal("viewer-proof", client.ProfileToken);
    }

    [Fact]
    public async Task ExplicitPinAndRatingClearsAreNullOnV2NotEmptyOrOmitted()
    {
        using var server = LoopbackApiServer.InOrder(Saved);
        using var client = Create(server);
        client.Profiles.Management.Begin(Primary, "proof");
        var form = new ProfileForm(new Profile { Id = "child", Name = "Kids", HasPin = true, MaxContentRating = "PG" });
        form.TogglePin(false);
        form.Access = form.Access.WithRating(null);
        await client.Profiles.UpdateAsync("child", form.BuildUpdate());
        using var json = JsonDocument.Parse(server.Requests[0].Body);
        Assert.Equal(JsonValueKind.Null, json.RootElement.GetProperty("pin").ValueKind);
        Assert.Equal(JsonValueKind.Null, json.RootElement.GetProperty("max_content_rating").ValueKind);
        Assert.False(json.RootElement.TryGetProperty("allowed_library_ids", out _));
        Assert.False(json.RootElement.TryGetProperty("max_advisory_age", out _));
        Assert.False(json.RootElement.TryGetProperty("max_playback_quality", out _));
    }

    [Fact]
    public async Task UnchangedPinIsAbsentAndNewPinIsAString()
    {
        using var server = LoopbackApiServer.InOrder(Saved, Saved);
        using var client = Create(server);
        client.Profiles.Management.Begin(Primary, "proof");
        var form = new ProfileForm(new Profile { Id = "child", Name = "Kids", HasPin = true });
        await client.Profiles.UpdateAsync("child", form.BuildUpdate());
        form.ConfirmPin("9876");
        await client.Profiles.UpdateAsync("child", form.BuildUpdate());
        using var first = JsonDocument.Parse(server.Requests[0].Body);
        using var second = JsonDocument.Parse(server.Requests[1].Body);
        Assert.False(first.RootElement.TryGetProperty("pin", out _));
        Assert.Equal("9876", second.RootElement.GetProperty("pin").GetString());
    }

    [Fact]
    public async Task LibraryAndPinRequestsHaveNoProfileHeadersEvenWithAStaleViewer()
    {
        using var server = LoopbackApiServer.InOrder("""{"items":[{"id":"b","sort_order":2},{"id":"a","sort_order":1}]}""",
            """{"valid":true,"profile_token":"primary-proof"}""");
        using var client = Create(server);
        Assert.Equal(new[] { "a", "b" }, (await client.Profiles.ListLibrariesAsync()).Select(library => library.Id));
        Assert.Equal("primary-proof", await client.Profiles.VerifyPinAsync("primary", "1234"));
        Assert.Equal(2, server.Requests.Length);
        Assert.All(server.Requests, request =>
        {
            Assert.False(request.Headers.ContainsKey("X-Profile-Id"));
            Assert.False(request.Headers.ContainsKey("X-Profile-Token"));
            Assert.Equal("Bearer access", request.Headers["Authorization"]);
        });
        Assert.Equal("viewer", client.ProfileId);
    }

    [Fact]
    public async Task ManagerOverrideSurvivesACentralBearerRefresh()
    {
        using var server = LoopbackApiServer.InOrder(new(401, """{"status":401,"title":"Unauthorized"}"""),
            """{"access_token":"fresh-access","refresh_token":"fresh-refresh","expires_in":3600}""", Saved);
        using var client = Create(server);
        client.Profiles.Management.Begin(Primary, "proof");
        await client.Profiles.UpdateAsync("child", new ProfilePatch { Name = "Kids" });
        Assert.Equal("Bearer fresh-access", server.Requests[2].Headers["Authorization"]);
        Assert.Equal("primary", server.Requests[2].Headers["X-Profile-Id"]);
        Assert.Equal("proof", server.Requests[2].Headers["X-Profile-Token"]);
    }

    [Fact]
    public async Task StaleManagerReasksWrongPinThenRetriesTheRefusedWriteOnce()
    {
        using var server = LoopbackApiServer.InOrder(new(403, Stale), """{"valid":false}""", """{"valid":true,"profile_token":"fresh"}""", Saved);
        using var client = Create(server);
        var session = client.Profiles.Management;
        session.Begin(Primary, "old");
        var prompted = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        session.Changed += () => { if (session.Reverify is not null) prompted.TrySetResult(); };
        var save = client.Profiles.UpdateAsync("child", new ProfilePatch { Name = "Kids" });
        await prompted.Task.WaitAsync(TimeSpan.FromSeconds(5));
        await session.SubmitPinAsync("0000");
        Assert.Equal("Wrong PIN. Try again.", session.Reverify?.Error);
        await session.SubmitPinAsync("1234");
        Assert.Equal("child", (await save).Id);
        Assert.Null(session.Reverify);
        Assert.True(session.IsActive);
        Assert.Equal("fresh", server.Requests.Last().Headers["X-Profile-Token"]);
        Assert.Equal(server.Requests[0].Body, server.Requests[3].Body);
        Assert.Equal("viewer", client.ProfileId);
    }

    [Fact]
    public async Task CancelReverificationEndsManageModeWithoutASecondWrite()
    {
        using var server = LoopbackApiServer.InOrder(new LoopbackApiAnswer(403, Stale));
        using var client = Create(server);
        var session = client.Profiles.Management;
        session.Begin(Primary, "old");
        var prompted = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        session.Changed += () => { if (session.Reverify is not null) prompted.TrySetResult(); };
        var save = client.Profiles.UpdateAsync("child", new ProfilePatch { Name = "Kids" });
        await prompted.Task.WaitAsync(TimeSpan.FromSeconds(5));
        session.End();
        await Assert.ThrowsAsync<InvalidOperationException>(() => save);
        Assert.False(session.IsActive);
        Assert.Single(server.Requests);
    }

    [Theory]
    [InlineData(HttpStatusCode.Forbidden)]
    [InlineData(HttpStatusCode.ServiceUnavailable)]
    public async Task OtherFailuresAreNotReplayedOrReverified(HttpStatusCode status)
    {
        using var server = LoopbackApiServer.InOrder(new LoopbackApiAnswer((int)status,
            """{"status":403,"type":"https://siloserver.org/docs/api/v2/problems/forbidden","detail":"Not allowed"}"""));
        using var client = Create(server);
        client.Profiles.Management.Begin(Primary, "proof");
        var error = await Assert.ThrowsAsync<Problem>(() => client.Profiles.CreateAsync(new ProfileCreate { Name = "Kids" }));
        Assert.Equal("Not allowed", ProfileRepository.ErrorMessage(error, "Failed"));
        Assert.Equal("Failed", ProfileRepository.ErrorMessage(new InvalidDataException("private response details"), "Failed"));
        Assert.Null(client.Profiles.Management.Reverify);
        Assert.Single(server.Requests);
    }

    [Fact]
    public async Task DeletingTheSelectedProfileClearsOnlySelectionBeforeTheNextRead()
    {
        using var server = LoopbackApiServer.InOrder(new(204), """{"items":[]}""");
        using var client = Create(server);
        client.Profiles.Management.Begin(Primary, "proof");
        await client.Profiles.DeleteAsync("viewer");
        Assert.Null(client.ProfileId);
        Assert.Null(client.ProfileToken);
        Assert.True(client.Profiles.Management.IsActive);
        await client.GetProfilesAsync();
        Assert.Equal("DELETE /api/v2/profiles/viewer", $"{server.Requests[0].Method} {server.Requests[0].Target}");
        Assert.False(server.Requests[1].Headers.ContainsKey("X-Profile-Id"));
    }

    [Fact]
    public async Task AccountReplacementDropsManageProofBeforeAnyWrite()
    {
        using var server = LoopbackApiServer.InOrder();
        using var client = Create(server);
        client.Profiles.Management.Begin(Primary, "proof");
        client.SignIn(new TokenPair { AccessToken = "new-account", RefreshToken = "new-refresh" });
        Assert.False(client.Profiles.Management.IsActive);
        await Assert.ThrowsAsync<InvalidOperationException>(() => client.Profiles.CreateAsync(new ProfileCreate { Name = "Kids" }));
        Assert.Empty(server.Requests);
    }

    [Fact]
    public async Task CancelDuringPinVerificationNeverRenewsOrRetries()
    {
        var answer = new TaskCompletionSource<string?>(TaskCreationOptions.RunContinuationsAsynchronously);
        var session = new HouseholdManagementSession((_, _, _) => answer.Task, () => 1);
        session.Begin(Primary, "old");
        var calls = 0;
        var prompted = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        session.Changed += () => { if (session.Reverify is not null) prompted.TrySetResult(); };
        var save = session.RunAsync<bool>((_, _, _) => { calls++; throw new Problem { ResponseStatusCode = 403, Type = "https://siloserver.org/profile_verification_required" }; }, default);
        await prompted.Task.WaitAsync(TimeSpan.FromSeconds(5));
        var checking = session.SubmitPinAsync("1234");
        session.End();
        answer.SetResult("late-proof");
        await checking;
        await Assert.ThrowsAsync<InvalidOperationException>(() => save);
        Assert.False(session.IsActive);
        Assert.Equal(1, calls);
    }

    [Fact]
    public async Task ATemporaryPasswordSaysWhereToChangeIt()
    {
        // TvProfilePasswordChangeTest.kt: the 403 password_change_required problem, in v2's problem shape
        // (internal/apiv2 renders the middleware's refusal so), and the max_profiles a list carries.
        using var server = LoopbackApiServer.InOrder(
            new(403, """{"type":"https://siloserver.org/docs/api/v2/problems/password_change_required","title":"Password change required","status":403}"""),
            """{"items":[{"id":"a"}],"max_profiles":1}""");
        using var client = Create(server);
        var error = await Assert.ThrowsAnyAsync<Exception>(() => client.Profiles.ListAsync());
        Assert.True(ProfileRepository.IsPasswordChangeRequired(error));
        Assert.Equal(ProfileRepository.PasswordChangeRequiredMessage, ProfileRepository.ErrorMessage(error, "fallback"));
        Assert.False(ProfileRepository.IsPasswordChangeRequired(new Problem { Type = "https://siloserver.org/docs/api/v2/problems/forbidden" }));

        Assert.Single(await client.Profiles.ListAsync());
        Assert.Equal(1, client.Profiles.MaxProfiles);
    }
}
