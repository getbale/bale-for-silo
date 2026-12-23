using System.Text.Json;
using Bale.Core.Profiles;
using Microsoft.Kiota.Abstractions;

namespace Bale.Core.Tests;

/// <summary>
/// The login's renewal under load and in the way of something else. Each test runs on the class as it was too
/// (<c>today</c>), because these are the rules that can sign somebody out.
/// </summary>
public sealed class SessionRenewalTests
{
    private const string Refresh = "/api/v2/auth/refresh";
    private const string Renewed = """{"access_token":"new-at","refresh_token":"new-rt","expires_in":3600}""";
    private const string Profiles = """{"items":[{"id":"p1"}]}""";
    private const int Calls = 50;
    private static readonly LoopbackApiAnswer Unauthorized = new(401, """{"title":"Unauthorized","status":401}""");

    /// <summary>
    /// Answers 401 to the old bearer, but only once all <see cref="Calls"/> have been asked with it, so that every one of them
    /// needs the renewal.
    /// </summary>
    private static LoopbackApiServer RejectingTogether(Func<Task<LoopbackApiAnswer?>> renew)
    {
        var asked = 0;
        var together = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        return LoopbackApiServer.Of(async request =>
        {
            if (request.Path == Refresh) return await renew();
            if (request.Bearer == "new-at") return Profiles;
            if (Interlocked.Increment(ref asked) == Calls) together.SetResult();
            await together.Task;
            return Unauthorized;
        });
    }

    private static Task<IReadOnlyList<Profile>>[] AskOften(ISessionClient client) =>
        Enumerable.Range(0, Calls).Select(_ => client.GetProfilesAsync()).ToArray();

    private static int Renewals(LoopbackApiServer server) => server.Requests.Count(request => request.Path == Refresh);

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public async Task ManyRejectedCallsShareOneRenewalAndAreAllAnswered(bool today)
    {
        using var server = RejectingTogether(() => Task.FromResult<LoopbackApiAnswer?>(Renewed));
        using var client = SessionComparison.SignedIn(today, server.Uri);

        var answers = await Task.WhenAll(AskOften(client)).WaitAsync(TimeSpan.FromSeconds(60));

        Assert.All(answers, answer => Assert.Equal("p1", Assert.Single(answer).Id));
        Assert.Equal(1, Renewals(server));
        Assert.Equal(Calls, server.Requests.Count(request => request.Bearer == "old-at"));
        Assert.Equal(Calls, server.Requests.Count(request => request.Bearer == "new-at"));
        Assert.Equal(["refreshed"], client.Events);
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public async Task ManyRejectedCallsFailTogetherAfterTheOneExpiry(bool today)
    {
        var navigations = 0;
        var entered = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        var finish = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        using var server = RejectingTogether(() => Task.FromResult<LoopbackApiAnswer?>(Unauthorized));
        using var client = SessionComparison.SignedIn(today, server.Uri, () =>
        {
            Interlocked.Increment(ref navigations);
            entered.TrySetResult();
            return finish.Task;
        });

        var calls = AskOften(client);
        await entered.Task.WaitAsync(TimeSpan.FromSeconds(60));
        // The sign-in page is not open yet: no page may show a failure of its own.
        Assert.All(calls, call => Assert.False(call.IsCompleted));
        finish.SetResult();
        foreach (var call in calls)
        {
            var error = await Assert.ThrowsAnyAsync<ApiException>(() => call.WaitAsync(TimeSpan.FromSeconds(60)));
            Assert.Equal(401, error.ResponseStatusCode);
        }

        Assert.Equal((1, 1), (navigations, Renewals(server)));
        Assert.Equal(["expired"], client.Events);
        Assert.DoesNotContain(server.Requests, request => request.Bearer == "new-at");
    }

    /// <summary>What else can happen while the server thinks about the renewal.</summary>
    private static readonly Dictionary<string, Action<ISessionClient>> Meanwhile = new()
    {
        ["nothing"] = _ => { },
        ["signed out"] = client => client.Forget(),
        ["another account"] = client => client.SignIn("other-at", "other-rt"),
        ["the same account again"] = client => client.Restore("old-rt", "old-at", SessionComparison.Now.AddHours(1), "viewer"),
        ["another profile"] = client => client.UseProfile("child"),
        ["no profile"] = client => client.UseProfile(null),
    };

    public static TheoryData<string> MeanwhileNames => new(Meanwhile.Keys);

    [Theory]
    [MemberData(nameof(MeanwhileNames))]
    public async Task WhoeverIsSignedInMeanwhileStays(string meanwhile)
    {
        LoopbackApiAnswer[] renewals = [Renewed, Unauthorized, new(400), new(500), new(200), new(401, "<html>", "text/html"), LoopbackApiAnswer.Lost];
        // The call the bearer was rejected for: one of the account, one of the profile, one of its management.
        Func<ISessionClient, Task<object?>>[] calls =
        [
            async client => await client.GetProfilesAsync(), async client => await client.GetAccountAsync(), async client => await client.ReopenAsync(),
            async client => await client.UpdateAsync("p1", new ProfilePatch { Name = "Kids" }), async client => await client.VerifyPinAsync("p1", "0123"),
        ];
        foreach (var renewal in renewals)
        {
            foreach (var call in calls)
            {
                foreach (var due in new[] { false, true })
                {
                    var outcome = await SessionComparison.SameAsync((request, client) =>
                    {
                        if (request.Path != Refresh) return request.Bearer == "old-at" ? Unauthorized : """{"items":[],"id":"p1","valid":true,"profile_token":"proof"}""";
                        Meanwhile[meanwhile](client);
                        return renewal;
                    }, async client =>
                    {
                        if (due)
                        {
                            client.Restore("old-rt", "old-at", SessionComparison.Now.AddMinutes(1), "viewer", "viewer-proof");
                            client.Management.Begin(new() { Id = "primary" }, null);
                        }
                        return await call(client);
                    });
                    if (meanwhile == "signed out") Assert.DoesNotContain("-at", outcome.Login);
                    if (meanwhile == "another account")
                    {
                        Assert.Contains("other-at", outcome.Login);
                        Assert.DoesNotContain("expired", outcome.Events);
                    }
                }
            }
        }
    }

    /// <summary>A machine between the app and the server may answer with a page of its own: only the server's refusal ends the login.</summary>
    [Theory]
    [InlineData(400, "application/problem+json", "{}", false)]
    [InlineData(401, "application/problem+json", "{}", false)]
    [InlineData(401, "application/json", "", false)]
    [InlineData(401, null, "", false)]
    [InlineData(403, "application/problem+json", "{\"title\":\"Blocked\"}", false)]
    [InlineData(400, "text/html", "<html>", true)]
    [InlineData(401, "text/html", "<html>", true)]
    [InlineData(401, "application/json", "{", true)]
    [InlineData(404, "application/problem+json", "{}", true)]
    [InlineData(500, "application/problem+json", "{}", true)]
    public async Task OnlyARefusalByTheServerEndsTheLogin(int status, string? contentType, string body, bool kept)
    {
        foreach (var today in new[] { true, false })
        {
            using var server = LoopbackApiServer.Of(request => Task.FromResult<LoopbackApiAnswer?>(
                request.Path == Refresh ? new(status, body, contentType) : Unauthorized));
            using var client = SessionComparison.SignedIn(today, server.Uri);
            var before = client.Login;

            Assert.NotNull(await Record.ExceptionAsync(() => client.GetProfilesAsync()));

            if (kept) Assert.Equal(before, client.Login);
            else Assert.DoesNotContain("old-rt", client.Login.ToString());
            Assert.Equal(kept ? [] : ["expired"], client.Events);
            Assert.Equal(1, Renewals(server));
        }
    }

    /// <summary>
    /// Unlike before, and unlike Silo's own apps: a 403 without a problem document is a proxy's block. The server never says it to a
    /// renewal, and the login is still good when the block is gone.
    /// </summary>
    [Theory]
    [InlineData("text/html", "<html>")]
    [InlineData("application/json", "{}")]
    [InlineData(null, "")]
    public async Task AProxysBlockKeepsTheLogin(string? contentType, string body)
    {
        var blocked = true;
        using var server = LoopbackApiServer.Of(request => Task.FromResult<LoopbackApiAnswer?>(
            request.Path != Refresh ? request.Bearer == "new-at" ? Profiles : Unauthorized
                : blocked ? new LoopbackApiAnswer(403, body, contentType) : Renewed));
        using var client = SessionComparison.SignedIn(false, server.Uri);
        var before = client.Login;

        await Assert.ThrowsAsync<JsonException>(() => client.GetProfilesAsync());

        Assert.Equal(before, client.Login);
        Assert.Empty(client.Events);
        blocked = false;
        Assert.Single(await client.GetProfilesAsync());
        Assert.Equal(["refreshed"], client.Events);
    }

    /// <summary>A renewal sent on to another host, such as a proxy's sign-in page: what that host says is not about this login.</summary>
    [Theory]
    [InlineData(400)]
    [InlineData(401)]
    [InlineData(403)]
    public async Task AnotherHostsRefusalKeepsTheLogin(int status)
    {
        using var other = LoopbackApiServer.Of(_ => Task.FromResult<LoopbackApiAnswer?>(new(status, """{"title":"Sign in"}""")));
        using var server = LoopbackApiServer.Of(request => Task.FromResult<LoopbackApiAnswer?>(
            request.Path == Refresh ? new(302) { Headers = [("Location", other.Uri + "login")] } : Unauthorized));
        using var client = SessionComparison.SignedIn(false, server.Uri);
        var before = client.Login;

        await Assert.ThrowsAsync<JsonException>(() => client.GetProfilesAsync());

        Assert.Equal(before, client.Login);
        Assert.Empty(client.Events);
        Assert.Single(other.Requests);
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public async Task ARenewalWhoseAnswerIsLostKeepsTheLoginForTheNextCall(bool today)
    {
        var renewals = 0;
        using var server = LoopbackApiServer.Of(request => Task.FromResult<LoopbackApiAnswer?>(
            request.Path == Refresh ? ++renewals == 1 ? LoopbackApiAnswer.Lost : Renewed : request.Bearer == "new-at" ? Profiles : Unauthorized));
        using var client = SessionComparison.SignedIn(today, server.Uri);
        var before = client.Login;

        await Assert.ThrowsAsync<HttpRequestException>(() => client.GetProfilesAsync());

        // Asked once: the server may have renewed it, and the token it was asked with must not be spent twice in a row.
        Assert.Equal(1, renewals);
        Assert.Equal(before, client.Login);
        Assert.Empty(client.Events);
        Assert.Single(await client.GetProfilesAsync());
        Assert.Equal(["refreshed"], client.Events);
    }

    /// <summary>
    /// The page that asked is left while the server renews: the renewal goes on, and whoever asks next takes its answer. Before, it
    /// ended with the page, and the new tokens were lost.
    /// </summary>
    [Fact]
    public async Task ARenewalGoesOnWhenThePageThatAskedIsLeft()
    {
        var renewals = 0;
        var asked = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        var answer = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        using var server = LoopbackApiServer.Of(async request =>
        {
            if (request.Path != Refresh) return request.Bearer == "new-at" ? Profiles : Unauthorized;
            renewals++;
            asked.TrySetResult();
            await answer.Task;
            return Renewed;
        });
        using var client = SessionComparison.SignedIn(false, server.Uri);
        using var left = new CancellationTokenSource();

        var first = client.GetProfilesAsync(left.Token);
        await asked.Task.WaitAsync(TimeSpan.FromSeconds(60));
        var second = client.GetProfilesAsync();
        left.Cancel();

        // The page doesn't wait for the server.
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => first.WaitAsync(TimeSpan.FromSeconds(60)));
        Assert.Empty(client.Events);
        answer.SetResult();
        Assert.Single(await second.WaitAsync(TimeSpan.FromSeconds(60)));
        Assert.Equal(1, renewals);
        Assert.Equal(["refreshed"], client.Events);
    }

    /// <summary>A page that waits for its turn and is left takes its place in the queue with it.</summary>
    [Fact]
    public async Task WhoeverLeftTheQueueStartsNoRenewal()
    {
        var renewals = 0;
        var asked = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        var answer = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        using var server = LoopbackApiServer.Of(async request =>
        {
            if (request.Path != Refresh) return Unauthorized;
            renewals++;
            asked.TrySetResult();
            await answer.Task;
            return new(500, "{}");
        });
        using var client = SessionComparison.SignedIn(false, server.Uri);
        using var left = new CancellationTokenSource();

        var first = client.GetProfilesAsync();
        await asked.Task.WaitAsync(TimeSpan.FromSeconds(60));
        var queued = Enumerable.Range(0, 5).Select(_ => client.GetProfilesAsync(left.Token)).ToArray();
        while (server.Requests.Count(request => request.Path != Refresh) < 6) await Task.Delay(10);
        await Task.Delay(100);
        left.Cancel();
        foreach (var call in queued) await Assert.ThrowsAnyAsync<OperationCanceledException>(() => call.WaitAsync(TimeSpan.FromSeconds(60)));
        answer.SetResult();

        await Assert.ThrowsAnyAsync<ApiException>(() => first.WaitAsync(TimeSpan.FromSeconds(60)));
        Assert.Equal(1, renewals);
    }
}
