using Bale.Core.Auth;
using Bale.Core.Connection;
using Bale.Core.Native;
using Bale.Core.Tests.Reference;

namespace Bale.Core.Tests;

/// <summary>
/// The calls of native/bale-core/src/account_calls/device.rs against the generated client they replaced: the same requests,
/// results and failures, whatever the server answers. native/bale-cli signs in with the same calls; the app's page is Rust, with the recorded
/// answers of a name and a password (native/bale-app/src/sign_in_page/tests/recorded_sign_ins.rs).
/// </summary>
public sealed class SignInCallsTests
{
    /// <summary>Part of the device code, so that nothing a call gives back may contain it.</summary>
    private const string Secret = "s3cret";

    /// <summary>Fits every call, and is a problem document as well.</summary>
    private const string Document = """
        {"type":"https://siloserver.org/docs/api/v2/problems/local_login_disabled","title":"Forbidden","detail":"Use your phone","status":"approved",
         "password_login":false,"items":[{"id":"local","mode":"credentials","display_name":"Local"},{"id":"o","mode":"oauth","display_name":"Example"},
         {"id":"d","mode":"credentials","display_name":"Directory"},{"id":"o2","mode":"oauth","display_name":"Second"}],
         "state":"not_configured","cancel":true,"opened_signal":false,
         "device_code":"dc-1","user_code":"48217730","verification_uri":"https://silo.example.com/activate",
         "verification_uri_complete":"https://silo.example.com/activate?code=48217730","expires_at":"2026-12-23T12:10:00.123456789+01:00","expires_in":600,"interval":7,
         "opened":true,"poll_after":3,"profile_id":"p7","profile_token":"proof",
         "access_token":"at","refresh_token":"rt","user":{"id":"u1","username":"fox","role":"user"},
         "tokens":{"access_token":"at","refresh_token":"rt","expires_in":3600,"user":{"id":"u1","username":"fox","role":"admin"}}}
        """;

    private static readonly DeviceLoginTicket Ticket = new($"{Secret}-code", "48217730", "https://silo.example.com/activate", "",
        SessionComparison.Now.AddMinutes(10), TimeSpan.FromSeconds(5));

    /// <summary>Each call, and where it goes.</summary>
    private static readonly Dictionary<string, (string Path, Func<SignInPage, Task<object?>> Run)> Calls = new()
    {
        ["device.capability"] = ("/api/v2/auth/device/capability", page => page.CapabilityAsync()),
        ["device.start"] = ("/api/v2/auth/device/start", page => page.StartAsync("Test \"Xbox\" é", "xbox")),
        ["device.poll"] = ("/api/v2/auth/device/poll", page => page.WaitAsync(Ticket)),
        ["device.cancel"] = ("/api/v2/auth/device/cancel", page => page.CancelAsync(Ticket)),
    };

    public static TheoryData<string> CallNames => new(Calls.Keys);

    /// <summary>What the sign-in page asks a server: of the classes, or of what they were.</summary>
    private sealed record SignInPage(
        Func<Task<object?>> CapabilityAsync,
        Func<string, string, Task<object?>> StartAsync,
        Func<DeviceLoginTicket, Task<object?>> WaitAsync,
        Func<DeviceLoginTicket, Task<object?>> CancelAsync,
        List<string> Events,
        IDisposable[] Connections) : IDisposable
    {
        public void Dispose()
        {
            foreach (var connection in Connections) connection.Dispose();
        }
    }

    private static SignInPage Open(bool today, Uri server)
    {
        var events = new List<string>();
        void Opened() => events.Add("opened");
        Task Delay(TimeSpan time, CancellationToken _)
        {
            events.Add($"waited {time}");
            // A code nobody approves is asked about for as long as it lasts.
            return events.Count < 5 ? Task.CompletedTask : Task.FromException(new InvalidOperationException("still waiting"));
        }

        if (today)
        {
            var connection = new SiloConnection(server, SessionComparison.Identity);
            var device = new DeviceLoginFlowReference(connection.Api, SessionComparison.Time, Delay);
            return new(async () => await device.GetCapabilityAsync() is { } can ? new { State = can.State?.ToString().Replace("_", ""), can.Cancel, can.OpenedSignal } : null,
                async (name, platform) => await device.StartAsync(name, platform), async ticket => await device.WaitForApprovalAsync(ticket, Opened),
                ticket => UnlessBusyAsync(async () => { await device.CancelAsync(ticket); return null; }), events, [connection]);
        }
        else
        {
            var connection = new BaleCoreApi(ServerAddress.ToBaseUrl(server), SiloRequestHeaders.All(SessionComparison.Identity));
            var device = new DeviceLoginFlow(connection, SessionComparison.Time, Delay);
            return new(async () => await device.GetCapabilityAsync() is { } can ? new { State = can.State?.ToString().ToLowerInvariant() is { } state ? Capital(state) : null, can.Cancel, can.OpenedSignal } : null,
                async (name, platform) => await device.StartAsync(name, platform), async ticket => await device.WaitForApprovalAsync(ticket, Opened),
                async ticket => { await device.CancelAsync(ticket); return null; }, events, [connection]);
        }
    }

    /// <summary>
    /// The class was to go on after a refusal, but the generated client has an exception of its own for a server that stayed busy,
    /// which got past it. Now that is a refusal like any other.
    /// </summary>
    private static async Task<object?> UnlessBusyAsync(Func<Task<object?>> call)
    {
        try
        {
            return await call();
        }
        catch (AggregateException busy) when (busy.InnerExceptions[^1] is ApiException) { return null; }
    }

    /// <summary>As the generated enum has its names: "Notconfigured".</summary>
    private static string Capital(string name) => char.ToUpperInvariant(name[0]) + name[1..];

    private static async Task<SessionOutcome> RunAsync(bool today, Func<LoopbackApiRequest, LoopbackApiAnswer?> answer, Func<SignInPage, Task<object?>> scenario)
    {
        using var server = LoopbackApiServer.Of(request => Task.FromResult(answer(request)));
        using var page = Open(today, server.Uri);
        object? result = null;
        var error = await Record.ExceptionAsync(async () => result = await scenario(page).WaitAsync(TimeSpan.FromSeconds(30)));
        return new(SessionComparison.Text(result), error, "", [.. page.Events], server.Requests);
    }

    private static async Task<SessionOutcome> SameAsync(object about, Func<LoopbackApiRequest, LoopbackApiAnswer?> answer, Func<SignInPage, Task<object?>> scenario)
    {
        try
        {
            return SessionComparison.AssertSame(await RunAsync(true, answer, scenario), await RunAsync(false, answer, scenario));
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
        foreach (var answer in SessionComparison.Answers(Document))
        {
            var outcome = await SameAsync(answer, _ => answer, run);
            Assert.All(outcome.Requests, request => Assert.Equal(path, request.Path));
            Assert.All(outcome.Requests, request => Assert.Null(request.Bearer));
        }
    }

    [Theory]
    [MemberData(nameof(CallNames))]
    public async Task ARedirectIsFollowedAsBefore(string name)
    {
        var (path, run) = Calls[name];
        foreach (var end in new LoopbackApiAnswer[] { Document, new(200), new(401, Document), new(200, "<html>", "text/html") })
        {
            using var other = LoopbackApiServer.Of(_ => Task.FromResult<LoopbackApiAnswer?>(end));
            foreach (var target in new[] { "/moved?x=1", other.Uri + "moved" })
            {
                foreach (var status in new[] { 301, 302, 303, 307, 308 })
                {
                    var answer = new LoopbackApiAnswer(status) { Headers = [("Location", target)] };
                    await SameAsync((answer, target, end), request => request.Path == path ? answer : end, run);
                }
            }
            Assert.All(other.Requests, request => Assert.Empty(request.Body));
            Assert.All(other.Requests, request => Assert.DoesNotContain(request.Headers, header => header.Key.StartsWith("X-", StringComparison.OrdinalIgnoreCase)));
        }
    }

    [Theory]
    [MemberData(nameof(CallNames))]
    public async Task ALostConnectionIsTakenAsBefore(string name) =>
        await SameAsync(name, _ => LoopbackApiAnswer.Lost, Calls[name].Run);

    [Theory]
    [MemberData(nameof(CallNames))]
    public async Task OddFieldsAreReadAsBefore(string name)
    {
        for (var seed = 0; seed < 300; seed++)
        {
            var answer = new LoopbackApiAnswer(200, new CatalogAnswerGenerator(new Random(seed)).SignIn());
            await SameAsync($"seed {seed}: {answer}", _ => answer, Calls[name].Run);
        }
    }

    [Theory]
    [MemberData(nameof(CallNames))]
    public async Task NoFailureShowsASecret(string name)
    {
        var failures = 0;
        foreach (var answer in SessionComparison.FailuresWith(Secret))
        {
            var outcome = await RunAsync(false, _ => answer, Calls[name].Run);
            Assert.DoesNotContain(Secret, outcome.Result);
            if (outcome.Error is null) continue;
            failures++;
            SessionComparison.AssertShowsNo(Secret, outcome.Error);
        }
        Assert.NotEqual(0, failures);
    }
}
