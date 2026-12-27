namespace Bale.Core.Tests;

/// <summary>
/// What the app does for sign-in (native/bale-app's sign_in_page, which has the tests of the page itself), and which page
/// comes first. Both compile only on Windows, so they are pinned by source here.
/// </summary>
public class RustAppPageSignInWiringTests
{
    private static readonly string Page = Read("RustAppPage.SignIn.cs");
    private static readonly string Start = Read("Services/StartPage.cs");

    [Theory]
    [InlineData("find_servers")]
    [InlineData("consent")]
    [InlineData("use_server")]
    [InlineData("forget_server")]
    [InlineData("connect")]
    [InlineData("keep_branding")]
    [InlineData("qr_code")]
    [InlineData("signed_in")]
    [InlineData("leave_app")]
    public void EveryRequestIsAnswered(string request) => Assert.Contains($"case \"{request}\"", Page);

    /// <summary>
    /// A saved login is not sent, and not even read, before the viewer agreed to a server without encryption: Rust doesn't open
    /// such an account (native/bale-core/src/app_session/tests/start.rs).
    /// </summary>
    [Fact]
    public void ASavedLoginWaitsForTheConsent()
    {
        InOrder(Section(Start, "internal static bool TryRestore(", "private static void Show("),
            "AppSession.OpenSaved(server) is not { } account) return false;", "Session.Restore(account);", "Session.ContinueToHome(frame, choose);",
            "return true;");
        InOrder(Section(Read("Services/Session.cs"), "public static void Connect(", "private static SiloClient? LetGo("),
            "RequiresHttpApproval(server)) throw", "Disconnect();", "new SiloClient(server", "client.BecomeOpen();");
        InOrder(Section(Page, "private static void ConnectTo(", "private static string? QrCode("), "servers.RequiresHttpApproval(server)) return;",
            "Session.Connect(server);");
        InOrder(Section(Page, "private void UseServer(", "private void Save("), "if (request.GetProperty(\"allows_http\").GetBoolean())",
            "servers.ApproveHttp(server);", "StartPage.TryRestore(", "TellSaved(servers.Snapshot);", "TellServerReady(");
        Assert.Single(Matches(Page, "ApproveHttp("));
    }

    /// <summary>A list that can't be read stays as it is, and so do the logins in the vault: the page gets no list at all.</summary>
    [Fact]
    public void AListThatCantBeReadIsNotReplaced()
    {
        InOrder(Section(Start, "internal static void Open(", "internal static void OpenExpired("), "try", "_ = AppSettings.Servers;",
            "AppSession.OpenPage();", "catch (Exception ex)", "reason = SignInReason.UnreadableList;", "Show(frame, RustAppEntry.SignIn(reason, choose));");
        Assert.Contains("Servers = reason == SignInReason.UnreadableList ? null : AppSettings.Servers", Read("Views/RustAppEntry.cs"));
    }

    /// <summary>
    /// Rust says which one, and what it says is logged (native/bale-core/src/app_session/tests/start.rs). Nothing behind it.
    /// </summary>
    [Fact]
    public void TheFirstPageIsTheOneTheSavedAccountsLeadTo()
    {
        InOrder(Section(Start, "internal static void Open(", "internal static void OpenExpired("), "AppSession.OpenPage();",
            "Connection route=", "AppOpens.ChangeAccount", "Show(frame, RustAppEntry.ChangeAccount());", "return;", "AppOpens.Account",
            "Session.Restore(opens);", "Session.ContinueToHome(frame, choose);", "return;",
            "AppOpens.Address ? SignInReason.Address : SignInReason.Login");
        InOrder(Section(Start, "private static void Show(", "\n}"), "frame.Navigate(typeof(RustAppPage), page);", "frame.BackStack.Clear();");
        Assert.Contains("StartPage.OpenExpired(frame);", Read("Services/Session.cs"));
    }

    /// <summary>Back never leads from Home to the sign-in it came from.</summary>
    [Fact]
    public void BackFromTheAppNeverLeadsToTheSignIn() =>
        InOrder(Read("App.xaml.cs"), "!frame.CanGoBack || frame.BackStack[^1].Parameter is RustAppEntry { Kind: RustAppEntry.SignInKind }",
            "return false;", "frame.GoBack();");

    /// <summary>A new server is saved and opened in one step, and the pages of the old one go.</summary>
    [Fact]
    public void ANewServerIsOpenedAndTheOldOnesPagesGo()
    {
        InOrder(Section(Page, "private void UseServer(", "private void Save("), "if (isNew) Save(", "SignInReason.Expired && !isNew",
            "if (!entry.IsPreview && !signsInAgain && StartPage.TryRestore(", "return;", "catch (Exception error)", "Tell(\"server_refused\");");
        InOrder(Section(Page, "private void Save(", "private static void ForgetServer("), "if (entry.IsPreview)", "servers.AddAndActivate(server, name, id);",
            "return;", "Session.ActivateServer(server, name, id);", "Frame.BackStack.Clear();");
    }

    /// <summary>
    /// The login itself stays in Rust, which keeps it for the open server only and once (native/bale-core/src/app_session/tests/client.rs):
    /// the app hears a number for it.
    /// </summary>
    [Fact]
    public void AFinishedSignInGoesOnToTheProfiles()
    {
        InOrder(Section(Page, "private void KeepLogin(", "\n}"), "Session.Client ?? throw", "client.KeepSignIn(ticket);", "catch (Exception error)",
            "TellSignInKept(false);", "return;", "TellSignInKept(true);", "Session.ContinueToHome(Frame);");
        Assert.DoesNotContain("token", Page, StringComparison.OrdinalIgnoreCase);
        Assert.DoesNotContain("error.Message", Page, StringComparison.Ordinal);
    }

    /// <summary>The debug server's fixtures reach neither the session, the settings nor the saved list.</summary>
    [Fact]
    public void APreviewSignsNobodyIn()
    {
        foreach (var request in new[] { "connect", "keep_branding", "signed_in" }) Assert.Contains($"case \"{request}\" when !entry.IsPreview:", Page);
        var first = Section(Read("Services/DebugServer.cs"), "var first = path switch", "return (\"200 OK\", \"connection preview opened;");
        foreach (var (path, sample) in new[]
        {
            ("/show/server", "Address"), ("/show/server/http-warning", "Consent"), ("/show/server/discovery", "Nearby"),
            ("/show/login/expired", "Expired"), ("/show/login/password", "Password"), ("_", "Code"),
        }) Assert.Contains((path == "_" ? "_" : $"\"{path}\"") + $" => SignInSample.{sample},", first);
        InOrder(first, "CloseAuthPreview(frame, all: true);", "RustAppEntry.SignInPreview(fixture, first)");
    }

    /// <summary>The search on the network, and the question about HTTP, end with the page. Back declines the question.</summary>
    [Fact]
    public void NothingOfThePageOutlastsIt()
    {
        InOrder(Section(Page, "private void LeaveSignIn()", "private void FindServers("), "_discovery?.Dispose();", "_consent?.Hide();");
        InOrder(Section(Page, "private void FindServers(", "private void ShowConsent("), "_discovery?.Dispose();", "if (!on) return;", "if (!_wasLeft)",
            "_discovery.Start();");
        var page = Read("RustAppPage.xaml.cs");
        InOrder(Section(page, "private void Close()", "private void OnSuspending("), "LeaveSignIn();", "_rust?.Dispose();");
        Assert.Contains("_consent?.IsOpen == true", Section(page, "private bool HoldsFocusElsewhere()", "internal bool RouteFocus("));
        Assert.Contains("_consent?.Dismiss() == true", Section(page, "public bool OnBack()", "return true;"));
        Assert.Contains("initialFocus: SkylineModalDialogAction.Secondary, primaryDismisses: false, secondaryDismisses: true);", Page);
    }

    private static string[] Matches(string text, string part) => text.Split(part)[1..];

    private static string Read(string name) =>
        File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "xbox-src", name)).ReplaceLineEndings("\n");

    private static string Section(string text, string from, string to)
    {
        var start = text.IndexOf(from, StringComparison.Ordinal);
        Assert.True(start >= 0, from);
        var end = text.IndexOf(to, start, StringComparison.Ordinal);
        Assert.True(end > start, to);
        return text[start..end];
    }

    private static void InOrder(string text, params string[] parts)
    {
        var at = -1;
        foreach (var part in parts)
        {
            var next = text.IndexOf(part, at + 1, StringComparison.Ordinal);
            Assert.True(next > at, "out of order or missing: " + part);
            at = next;
        }
    }
}
