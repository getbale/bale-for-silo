using Bale.Core.Auth;
using Bale.Core.Profiles;
using Microsoft.Kiota.Abstractions;

namespace Bale.Core.Tests;

/// <summary>
/// A password, and what makes, changes or deletes a profile, reaches the server once. Neither a busy server nor a connection
/// that is lost after the request makes the app send it again.
/// </summary>
public sealed class SentOnceTests
{
    private static readonly Dictionary<string, Func<ISessionClient, Task>> Calls = new()
    {
        ["POST"] = client => client.CreateAsync(new ProfileCreate { Name = "Kids", Pin = "0123" }),
        ["PATCH"] = client => client.UpdateAsync("p1", new ProfilePatch { Name = "Kids" }),
        ["DELETE"] = client => client.DeleteAsync("p1"),
    };

    /// <summary>The refusals a client may answer by asking again, at once.</summary>
    internal static readonly LoopbackApiAnswer[] Failures =
        [.. new[] { 429, 502, 503, 504 }.Select(status => new LoopbackApiAnswer(status, "{}") { Headers = [("Retry-After", "0")] }), LoopbackApiAnswer.Lost];

    public static TheoryData<string> Methods => new(Calls.Keys);

    internal static void AssertIsFailure(LoopbackApiAnswer answer, Exception? error)
    {
        if (answer == LoopbackApiAnswer.Lost) Assert.IsType<HttpRequestException>(error);
        else Assert.Equal(answer.Status, Assert.IsAssignableFrom<ApiException>(error).ResponseStatusCode);
    }

    [Theory]
    [MemberData(nameof(Methods))]
    public async Task AFailureIsNotAnsweredByAskingAgain(string method)
    {
        // On a connection that was used before, a lost answer may only mean that the server had closed it meanwhile. Other
        // requests are sent again then.
        foreach (var used in new[] { false, true })
        {
            foreach (var failure in Failures)
            {
                using var server = LoopbackApiServer.Of(request =>
                    Task.FromResult<LoopbackApiAnswer?>(request.Method == method ? failure : """{"items":[]}"""));
                using var client = SessionComparison.SignedIn(false, server.Uri);
                if (used) await client.GetProfilesAsync();

                var error = await Record.ExceptionAsync(() => Calls[method](client).WaitAsync(TimeSpan.FromSeconds(30)));

                AssertIsFailure(failure, error);
                Assert.Single(server.Requests, request => request.Method == method);
            }
        }
    }

    /// <summary>The one exception: the server did nothing for a call whose login it rejected.</summary>
    [Theory]
    [MemberData(nameof(Methods))]
    public async Task OnlyTheRenewedLoginSendsItAgain(string method)
    {
        using var server = LoopbackApiServer.Of(request => Task.FromResult<LoopbackApiAnswer?>(request.Path == "/api/v2/auth/refresh"
            ? """{"access_token":"new-at","refresh_token":"new-rt","expires_in":3600}""" : new LoopbackApiAnswer(401, "{}")));
        using var client = SessionComparison.SignedIn(false, server.Uri);

        var error = await Record.ExceptionAsync(() => Calls[method](client).WaitAsync(TimeSpan.FromSeconds(30)));

        Assert.Equal(401, Assert.IsAssignableFrom<ApiException>(error).ResponseStatusCode);
        Assert.Equal(["old-at", null, "new-at"], server.Requests.Select(request => request.Bearer));
        Assert.Equal(["refreshed"], client.Events);
    }

    /// <summary>Nor does a rejected one, or a server that says to ask elsewhere.</summary>
    [Fact]
    public async Task APasswordIsSentOnceWhateverBecomesOfIt()
    {
        LoopbackApiAnswer[] answers = [.. Failures, new(401, "{}"), .. new[] { 301, 302, 303, 307, 308 }.Select(status => new LoopbackApiAnswer(status) { Headers = [("Location", "/moved")] })];
        foreach (var used in new[] { false, true })
        {
            foreach (var answer in answers)
            {
                using var server = LoopbackApiServer.Of(request => Task.FromResult<LoopbackApiAnswer?>(request.Method == "POST" ? answer : """{"items":[]}"""));
                using var signIn = new PasswordSignIn(server.Uri, SessionComparison.Identity);
                if (used) await signIn.GetOptionsAsync();

                var result = await signIn.SubmitAsync("viewer", "password", new()).WaitAsync(TimeSpan.FromSeconds(30));

                Assert.Null(result.Tokens);
                Assert.NotNull(result.Error);
                Assert.Equal(used ? 2 : 1, server.Requests.Length);
                Assert.Equal("""{"password":"password","username":"viewer"}""", server.Requests[^1].Body);
            }
        }
    }
}
