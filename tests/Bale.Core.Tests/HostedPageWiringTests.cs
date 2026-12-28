using static Bale.Core.Tests.XboxSource;

namespace Bale.Core.Tests;

/// <summary>What the app does for the pages that Rust draws, which have their own tests in native/bale-app.</summary>
public sealed class HostedPageWiringTests
{
    private static readonly string Page = Read("Services/HostedPage.cs");
    private static readonly string Titles = Read("Services/HostedPage.Titles.cs");
    private static readonly string Settings = Read("Services/HostedPage.Settings.cs");
    private static readonly string Calls = Read("Services/PagesWindow.Calls.cs");
    private static readonly string Session = Read("Services/Session.cs");

    /// <summary>host.rs's requests that reach the host; the others are Rust's own (navigation, the session, the connection, the settings of this Xbox, or what is over a page).</summary>
    [Theory]
    [InlineData("page")]
    [InlineData("names")]
    [InlineData("focused")]
    [InlineData("focused_field")]
    [InlineData("bar_items")]
    [InlineData("prepare_player")]
    public void EveryRequestIsAnswered(string request) =>
        Assert.Contains($"case \"{request}\"", Page + Titles);

    // ---- On screen, and for whom

    /// <summary>bale_ui still asks and answers while the page fades out, and a title to play may only be here by then.</summary>
    [Fact]
    public void APageThatWasLeftOpensNothing()
    {
        InOrder(Method(Page, "internal void OnRequest("), "if (isOnScreen && isCurrent) OnShellRequest(", "if (OnReadingRequest(",
            "if (isOnScreen && isCurrent && OnTitleRequest(", "OnSettingsRequest(what, request, isCurrent);");
        InOrder(Method(Titles, "internal async Task LoadPlayAsync("), "await CardPlayback.RequestAsync(client, contentId, library);",
            "if (_wasLeft || !IsForViewer) return;", "PagesWindow.Prepare(request);", "WindowEvent.PlayReady(Page.Id)");
        InOrder(Method(Settings, "private void OnSettingsRequest("), "if (!isCurrent", "return;", "RememberBufferingQuality(");
    }

    /// <summary>What the page follows ends with it. The rest of its visit is Rust's (native/bale-native/src/app_abi/run.rs).</summary>
    [Fact]
    public void NothingOfThePageOutlastsIt() => InOrder(Method(Page, "internal void Close()"), "_wasLeft = true;", "_headStart = null;");

    // ---- A title

    /// <summary>
    /// The sound and the language come with each visit. The display is the console's (native/bale-native/src/console), and what the
    /// player left is Rust's too (navigation/tests/player.rs).
    /// </summary>
    [Fact]
    public void AVisitBringsTheConsolesFacts()
    {
        InOrder(Method(Titles, "private static AppPlayback Playback("), "XboxAudioCapabilities.Current", "client.Settings.AudioLanguage");
        Assert.Contains("playback: IsTitle && _client is { } player ? Playback(player) : null", Page);
    }

    [Fact]
    public void ThePlayersEndCountsAfterItsLastReport() =>
        InOrder(Read("PlayerPage.xaml.cs"), "private async Task StopAttemptAsync()", "await StopSessionAsync(attempt, position);", "finally",
            "attempt.Client.Detail.NoteChange();", "public bool OnBack()");

    /// <summary>The next episode is asked for in its series' library (native/bale-app/src/player_face/tests/up_next.rs), and keeps it.</summary>
    [Fact]
    public void TheNextEpisodeStaysInItsLibrary() =>
        Assert.Contains("TakeNext(start, _request?.Detail.LibraryId);", Read("PlayerPage.Face.cs"));

    // ---- Settings

    /// <summary>
    /// What the player reads of the settings stays with it. All the others are kept in Rust
    /// (native/bale-app/src/in_session/kept_for_page/tests.rs).
    /// </summary>
    [Fact]
    public void WhatThePlayerReadsIsKeptForIt()
    {
        InOrder(Method(Settings, "private void OnSettingsRequest("), "what == \"save_setting\"", "== \"buffering_quality_mode\"",
            "client.Settings.RememberBufferingQuality(mode)");
        Assert.Contains("new(client.SubtitleSettings.MatchDevice, client.Settings.RememberedBufferingQuality)", Settings);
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
            Assert.DoesNotContain(change, Page + Titles + Settings + Calls + Session);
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
