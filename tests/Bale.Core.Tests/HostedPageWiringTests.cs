using static Bale.Core.Tests.XboxSource;

namespace Bale.Core.Tests;

/// <summary>What the app does for the pages that Rust draws, which have their own tests in native/bale-app.</summary>
public sealed class HostedPageWiringTests
{
    private static readonly string Page = Read("Services/HostedPage.cs");
    private static readonly string Calls = Read("Services/PagesWindow.Calls.cs");
    private static readonly string Session = Read("Services/Session.cs");

    /// <summary>host.rs's requests that reach the host: what a screen reader reads. The others are Rust's own.</summary>
    [Theory]
    [InlineData("page")]
    [InlineData("names")]
    [InlineData("focused")]
    [InlineData("focused_field")]
    [InlineData("bar_items")]
    public void EveryRequestIsAnswered(string request) =>
        Assert.Contains($"case \"{request}\"", Page);

    // ---- On screen, and for whom

    /// <summary>bale_ui still asks and answers while the page fades out.</summary>
    [Fact]
    public void APageThatWasLeftOpensNothing()
    {
        InOrder(Method(Page, "internal void OnRequest("), "if (isOnScreen && isCurrent) OnShellRequest(", "OnReadingRequest(");
    }

    // ---- The session

    /// <summary>
    /// Who is signed in, on which server and with which profile is decided in Rust alone (native/bale-app/src/session_calls, with
    /// its tests): the app's client is made from the session that is open there, and goes with it.
    /// </summary>
    [Fact]
    public void TheClientFollowsTheOpenSession()
    {
        InOrder(Read("Services/PagesWindow.Asks.cs"), "case \"session\":", "Session.Follow();");
        InOrder(Method(Session, "internal static void Follow("), "Client = SiloClient.OfApp(before,", "if (!ReferenceEquals(before, Client)) before?.Dispose();");
        var client = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "SiloClient.AppPages.cs.txt"));
        // The same login with another profile: what was read for the one before isn't the next one's.
        InOrder(Method(client, "public static SiloClient? OfApp("), "return null;", "IsSameAs(native)", "native.Dispose();", "before.ForgetReadChoices();", "return before;");
        foreach (var change in new[] { ".SignIn(", ".UseProfile(", ".ForgetSession(", ".SignOutAsync(", ".RestoreSession(", "new SiloClient(" })
            Assert.DoesNotContain(change, Page + Calls + Session);
    }

    // ---- The debug server's made-up servers, accounts and profiles

    [Fact]
    public void PreviewsAreForTheDebugServerOnly()
    {
        var source = Read("Services/DebugServer.cs");
        Assert.StartsWith("#if DEBUG_SERVER", source);
        foreach (var route in new[] { "profiles/manage", "profile/create", "profile/edit", "profile/picture", "profile/pin" })
            Assert.Contains($"case (\"POST\", \"/show/{route}\"):", source);
        var show = source[source.IndexOf("        if (path is \"/show/profiles/manage\"", StringComparison.Ordinal)
            ..source.IndexOf("return (\"200 OK\", \"connection preview opened;", StringComparison.Ordinal)];
        InOrder(show, "\"/show/profile/create\" => WindowEvent.DebugPreview(\"new_profile\")", "\"/show/profile/edit\" => WindowEvent.DebugPreview(\"edit_profile\")",
            "\"/show/profile/picture\" => WindowEvent.DebugPreview(\"profile_picture\")", "WindowEvent.DebugPreview(\"profiles\"",
            "PagesWindow.Tell(");
        foreach (var (path, sample) in new[]
        {
            ("/show/server", "Address"), ("/show/server/http-warning", "Consent"), ("/show/server/discovery", "Nearby"),
            ("/show/login/expired", "Expired"), ("/show/login/password", "Password"), ("_", "Code"),
        }) Assert.Contains((path == "_" ? "_" : $"\"{path}\"") + $" => WindowEvent.DebugSignInPreview(SignInSample.{sample}),", show);
        Assert.DoesNotContain("Session.", show);
        Assert.DoesNotContain("AppSettings.", show);
        var script = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "bale-debug.sh"));
        foreach (var route in new[] { "profiles manage", "profile create", "profile edit", "profile picture", "profile pin" })
            Assert.Contains($"\"{route}\") route={route.Replace(' ', '/')} ;;", script);
    }
}
