using System.Text.Json;
using Bale.Core.Auth;
using Bale.Core.Connection;
using Bale.Core.Profiles;

namespace Bale.Core.Tests;

/// <summary>
/// The calls of native/bale-core/src/account_calls.rs against the generated client they replaced: the same requests, results,
/// failures, and the same login after them, whatever the server answers.
/// </summary>
public sealed class AccountCallsTests
{
    private const string Refresh = "/api/v2/auth/refresh";
    /// <summary>Part of every token, proof and PIN that a call is given, so that nothing it gives back may contain it.</summary>
    private const string Secret = "s3cret";

    /// <summary>Fits every call, and is a problem document as well.</summary>
    private const string Document = """
        {"type":"https://siloserver.org/docs/api/v2/problems/not_found","title":"Not found","detail":"No such profile","status":404,
         "access_token":"new-at","refresh_token":"new-rt","expires_in":3600,"id":"p1","username":"fox","role":"admin","name":"Kids",
         "avatar":"a","avatar_url":"/a.png","has_pin":true,"is_primary":false,"is_child":true,"max_content_rating":"PG",
         "library_restrictions_enabled":true,"allowed_library_ids":["b","a"],"quality_preference":"1080p","language":"en",
         "subtitle_language":"de","subtitle_mode":"always","show_forced_subtitles":true,"valid":true,"profile_token":"new-proof",
         "items":[{"id":"b","name":"B","type":"movies","sort_order":2},{"id":"a","name":"A","type":"series","sort_order":1},{"id":"c"}],"max_profiles":5}
        """;

    /// <summary>Each call, and where it goes.</summary>
    private static readonly Dictionary<string, (string Path, Func<ISessionClient, Task<object?>> Run)> Calls = new()
    {
        ["session.refresh"] = (Refresh, async client => await client.ResumeAsync($"{Secret}-saved-rt")),
        ["session.logout"] = ("/api/v2/auth/logout", async client => { await SignOutAsync(client); return null; }),
        ["account.me"] = ("/api/v2/account/me", async client => await client.GetAccountAsync()),
        ["account.libraries"] = ("/api/v2/user/libraries", async client => await client.ListLibrariesAsync()),
        ["account.libraries as a closed profile"] = ("/api/v2/user/libraries", async client => await client.ReopenAsync()),
        ["profiles.list"] = ("/api/v2/profiles", async client => (await client.GetProfilesAsync(), client.MaxProfiles)),
        ["profiles.verify_pin"] = ("/api/v2/profiles/p%2F1%20%C3%A9/verify-pin", async client => await client.GetProofAsync("p/1 é", $"{Secret}-pin")),
        ["profiles.verify_pin to open it"] = ("/api/v2/profiles/p1/verify-pin", async client => await client.VerifyPinAsync("p1", $"{Secret}-pin")),
        ["profiles.create"] = ("/api/v2/profiles", async client => await client.CreateAsync(New)),
        ["profiles.update"] = ("/api/v2/profiles/p%2F1%20%C3%A9", async client => await client.UpdateAsync("p/1 é", Change)),
        ["profiles.delete"] = ("/api/v2/profiles/viewer", async client => { await client.DeleteAsync("viewer"); return null; }),
    };

    private static ProfileCreate New => new()
    {
        Name = "Kids \"é\" <😀>", Avatar = "", Pin = $"{Secret}-pin", IsChild = true, MaxContentRating = "PG", LibraryRestrictionsEnabled = true,
        AllowedLibraryIds = ["b", "a"], SubtitleMode = "always",
    };

    private static ProfilePatch Change => new() { Name = "Kids", IsChild = false, AllowedLibraryIds = [], QualityPreference = "2160p", ClearPin = true, ClearRating = true };

    /// <summary>A page where JSON belongs came out of a sign-out as a failure, though the login had ended; now it doesn't (SiloClientTests).</summary>
    private static async Task SignOutAsync(ISessionClient client)
    {
        try
        {
            await client.SignOutAsync();
        }
        catch (Exception unreadable) when (client is not SessionClient && unreadable is JsonException or InvalidOperationException)
        {
        }
    }

    public static TheoryData<string> CallNames => new(Calls.Keys);

    /// <summary>The two refusals of a renewal that no longer end the login (SessionRenewalTests): a proxy's 403, and another host's.</summary>
    private static bool IsTakenOtherwise(string path, LoopbackApiAnswer answer, bool elsewhere = false) =>
        path == Refresh && (answer.Status == 403 || elsewhere && answer.Status is 400 or 401);

    /// <summary>Compares the two and, when they differ, says for which answer.</summary>
    private static async Task<SessionOutcome> SameAsync(object about, Func<LoopbackApiRequest, LoopbackApiAnswer?> answer,
        Func<ISessionClient, Task<object?>> scenario)
    {
        try
        {
            return await SessionComparison.SameAsync(answer, scenario);
        }
        catch (Exception error)
        {
            throw new Xunit.Sdk.XunitException($"With {about}: {error.Message}", error);
        }
    }

    [Theory]
    [MemberData(nameof(CallNames))]
    public async Task EveryAnswerIsTakenAsBefore(string name)
    {
        var (path, run) = Calls[name];
        foreach (var answer in SessionComparison.Answers(Document).Where(answer => !IsTakenOtherwise(path, answer)))
            await SameAsync(answer, request => request.Path == path ? answer : Document, run);
    }

    /// <summary>The bearer is rejected, or about to end: who is signed in after each answer to the renewal.</summary>
    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task EveryAnswerToARenewalIsTakenAsBefore(bool due)
    {
        foreach (var answer in SessionComparison.Answers(Document).Where(answer => !IsTakenOtherwise(Refresh, answer)))
        {
            await SameAsync(answer, request => request.Path == Refresh ? answer : request.Bearer == "new-at" ? Document : new LoopbackApiAnswer(401, Document), async client =>
            {
                if (due) client.Restore("old-rt", "old-at", SessionComparison.Now.AddMinutes(1), "viewer", "viewer-proof");
                return await client.GetProfilesAsync();
            });
        }
    }

    /// <summary>A server below a path of its own, which an address shows readable but sends escaped.</summary>
    [Theory]
    [InlineData("silo/")]
    [InlineData("mein server/ü/a%2Fb/")]
    public async Task AServersPathIsSentAsBefore(string path)
    {
        var targets = new List<string>();
        foreach (var today in new[] { true, false })
        {
            using var server = LoopbackApiServer.InOrder(Document);
            using var client = SessionComparison.SignedIn(today, new Uri(server.Uri, path));
            await client.GetProfilesAsync();
            targets.Add(Assert.Single(server.Requests).Target);
        }
        Assert.Equal(targets[0], targets[1]);
    }

    [Theory]
    [MemberData(nameof(CallNames))]
    public async Task ARedirectIsFollowedAsBefore(string name)
    {
        var (path, run) = Calls[name];
        LoopbackApiAnswer[] ends = [Document, new(200), new(401, Document), new(401), new(403), new(200, "<html>", "text/html")];
        foreach (var end in ends)
        {
            var asked = 0;
            using var other = LoopbackApiServer.Of(_ => Task.FromResult<LoopbackApiAnswer?>(end));
            foreach (var target in new[] { "/moved?x=1", other.Uri + "moved" })
            {
                if (IsTakenOtherwise(path, end, elsewhere: target != "/moved?x=1")) continue;
                foreach (var status in new[] { 301, 302, 303, 307, 308 })
                {
                    var answer = new LoopbackApiAnswer(status) { Headers = [("Location", target)] };
                    await SameAsync((answer, target, end), request =>
                        request.Path == path ? answer : request.Path == "/moved" ? end : Document, run);
                    // What reached the other host is the same, and nothing of the login is in it.
                    var there = other.Requests[asked..];
                    asked += there.Length;
                    Assert.Equal(0, there.Length % 2);
                    Assert.All(there, request => Assert.DoesNotContain(request.Headers, header =>
                        header.Key.StartsWith("X-", StringComparison.OrdinalIgnoreCase) || header.Key.Equals("Authorization", StringComparison.OrdinalIgnoreCase)));
                    Assert.All(there, request => Assert.Empty(request.Body));
                }
            }
        }
    }

    [Theory]
    [MemberData(nameof(CallNames))]
    public async Task ALostConnectionIsTakenAsBefore(string name)
    {
        var (path, run) = Calls[name];
        // A deletion was sent once more by the request layer; now it is sent once (SentOnceTests).
        if (name == "profiles.delete") return;
        var outcome = await SameAsync(name, request => request.Path == path ? LoopbackApiAnswer.Lost : Document, run);
        if (name != "session.logout") Assert.IsType<HttpRequestException>(outcome.Error);
    }

    [Theory]
    [MemberData(nameof(CallNames))]
    public async Task OddFieldsAreReadAsBefore(string name)
    {
        var (path, run) = Calls[name];
        for (var seed = 0; seed < 250; seed++)
        {
            var answer = new CatalogAnswerGenerator(new Random(seed)).Account();
            await SameAsync($"seed {seed}: {answer}", request => request.Path == path ? answer : Document, run);
        }
    }

    [Theory]
    [MemberData(nameof(CallNames))]
    public async Task NoFailureShowsASecret(string name)
    {
        var (path, run) = Calls[name];
        var failures = 0;
        foreach (var answer in SessionComparison.FailuresWith(Secret))
        {
            using var server = LoopbackApiServer.Of(request => Task.FromResult<LoopbackApiAnswer?>(request.Path == path ? answer : Document));
            using var client = SessionComparison.SignedIn(false, server.Uri);
            client.Restore($"{Secret}-rt", $"{Secret}-at", SessionComparison.Now.AddHours(1), "viewer", $"{Secret}-proof");
            client.Management.Begin(new() { Id = "primary" }, $"{Secret}-proof");

            if (await Record.ExceptionAsync(() => run(client)) is not { } error) continue;
            failures++;
            SessionComparison.AssertShowsNo(Secret, error);
        }
        // A sign-out keeps the server's answer to itself.
        if (name != "session.logout") Assert.NotEqual(0, failures);
    }

    [Fact]
    public void WhatHoldsASecretDoesNotShowItAsText()
    {
        object[] holders =
        [
            new TokenPair { AccessToken = Secret, RefreshToken = Secret }, new ProfileCreate { Pin = Secret }, new ProfilePatch { Pin = Secret },
            new RequestCredentials(Secret, "p1", Secret), new DeviceLoginTicket(Secret, "48217730", "", "", default, default),
            new DeviceLoginCode { DeviceCode = Secret }, new DeviceLoginPoll { ProfileToken = Secret, Tokens = new() { AccessToken = Secret } },
            new DeviceLoginResult(DeviceLoginOutcome.Approved, new() { AccessToken = Secret }, "p1", Secret),
            new PasswordSignInResult(new() { AccessToken = Secret }, null),
        ];
        Assert.All(holders, holder => Assert.DoesNotContain(Secret, holder.ToString()));
    }
}
