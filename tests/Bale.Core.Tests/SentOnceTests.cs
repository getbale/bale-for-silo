using Bale.Core.Auth;
using Bale.Core.Profiles;

namespace Bale.Core.Tests;

/// <summary>
/// A password reaches the server once. Neither a busy server nor a connection that is lost after the request makes the app send
/// it again. What changes a profile is Rust's (native/bale-core/src/account_calls/tests/recorded_answers.rs).
/// </summary>
public sealed class SentOnceTests
{
    /// <summary>The refusals a client may answer by asking again, at once.</summary>
    internal static readonly LoopbackApiAnswer[] Failures =
        [.. new[] { 429, 502, 503, 504 }.Select(status => new LoopbackApiAnswer(status, "{}") { Headers = [("Retry-After", "0")] }), LoopbackApiAnswer.Lost];

    internal static void AssertIsFailure(LoopbackApiAnswer answer, Exception? error)
    {
        if (answer == LoopbackApiAnswer.Lost) Assert.IsType<HttpRequestException>(error);
        else Assert.Equal(answer.Status, Assert.IsAssignableFrom<ApiException>(error).ResponseStatusCode);
    }

    /// <summary>Nor does one that is rejected, or a server that says to ask elsewhere.</summary>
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
