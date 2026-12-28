using static Bale.Core.Tests.XboxSource;

namespace Bale.Core.Tests;

/// <summary>What the app does for the pages that Rust draws, which have their own tests in native/bale-app.</summary>
public sealed class HostedPageWiringTests
{
    private static readonly string Page = Read("Services/HostedPage.cs");
    private static readonly string Titles = Read("Services/HostedPage.Titles.cs");
    private static readonly string Accounts = Read("Services/HostedPage.Accounts.cs");
    private static readonly string Settings = Read("Services/HostedPage.Settings.cs");
    private static readonly string Calls = Read("Services/PagesWindow.Calls.cs");
    private static readonly string Session = Read("Services/Session.cs");

    /// <summary>host.rs's requests that reach the host; the others are Rust's own (navigation, the session, or what is over a page).</summary>
    [Theory]
    [InlineData("page")]
    [InlineData("names")]
    [InlineData("focused")]
    [InlineData("focused_field")]
    [InlineData("bar_items")]
    [InlineData("save_setting")]
    [InlineData("keep_artwork")]
    [InlineData("save_filter")]
    [InlineData("preserve")]
    [InlineData("prepare_at_rest")]
    [InlineData("day")]
    [InlineData("warm_decoder")]
    [InlineData("prepare_player")]
    [InlineData("link")]
    [InlineData("read_connection")]
    [InlineData("test_speed")]
    [InlineData("reset_learned_limit")]
    [InlineData("connect")]
    [InlineData("qr_code")]
    public void EveryRequestIsAnswered(string request) =>
        Assert.Contains($"case \"{request}\"", Page + Titles + Accounts + Settings);

    // ---- On screen, and for whom

    /// <summary>bale_ui still asks and answers while the page fades out, and a title to play may only be here by then.</summary>
    [Fact]
    public void APageThatWasLeftOpensNothing()
    {
        InOrder(Method(Page, "internal void OnRequest("), "if (isOnScreen && isCurrent) OnShellRequest(", "if (OnReadingRequest(",
            "if (isOnScreen && isCurrent && OnTitleRequest(", "OnSettingsRequest(what, request, isCurrent);");
        InOrder(Method(Titles, "internal async Task LoadPlayAsync("), "await CardPlayback.RequestAsync(client, contentId, library);",
            "if (_wasLeft || !IsForViewer) return;", "PagesWindow.Prepare(request);", "WindowEvent.PlayReady(Page.Id)");
        InOrder(Method(Accounts, "private bool OnSignInRequest("), "case \"connect\":", "if (isOnScreen)", "case \"qr_code\":", "if (isOnScreen)");
        InOrder(Method(Settings, "private void OnSettingsRequest("), "if (!isCurrent", "return;", "switch (");
    }

    /// <summary>What the page follows ends with it. The rest of its visit is Rust's (native/bale-native/src/app_abi/run.rs).</summary>
    [Fact]
    public void NothingOfThePageOutlastsIt() => InOrder(Method(Page, "internal void Close()"), "_wasLeft = true;",
        "ConnectionSpeedService.Changed -= OnConnectionChanged;", "_rest?.Stop();");

    // ---- A title

    /// <summary>What the console can do comes with each visit; what the player left is Rust's (navigation/tests/player.rs).</summary>
    [Fact]
    public void AVisitBringsTheConsolesFacts()
    {
        InOrder(Method(Titles, "private static AppPlayback Playback("), "PlaybackClaims.RefreshVersionMatch();", "XboxAudioCapabilities.Current",
            "DisplayVersionMatch.Current");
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

    /// <summary>host.rs's <c>Setting</c>, and where each is kept.</summary>
    [Theory]
    [InlineData("buffering_quality_mode", "client.Settings.RememberBufferingQuality(mode)")]
    [InlineData("opens_last_profile", "StoredSettings.OpensLastProfile = isOn;")]
    [InlineData("audiobooks", "TopMenuSettings.SetShowAudiobooks(client, profile, isOn)")]
    [InlineData("uses_xbox_captions", "client.SubtitleSettings.SetMatchDevice(isOn)")]
    [InlineData("hardware_decoding", "StoredSettings.HardwareDecodingMode = HardwareDecoding.FromStored(value);")]
    [InlineData("sdr_white_nits", "StoredSettings.SdrWhiteNits = SdrBrightness.FromId(value)")]
    [InlineData("accent", "ProfileAccent.Save(value)")]
    public void EverySettingOfThisXboxIsKept(string setting, string kept)
    {
        var save = Method(Settings, "private void SaveSetting(");
        var from = save[save.IndexOf($"case \"{setting}\":", StringComparison.Ordinal)..];
        Assert.Contains(kept, from[..from.IndexOf("break;", StringComparison.Ordinal)]);
    }

    /// <summary>A choice of decoder counts for the next version that is picked, and one of the launch ends the offer.</summary>
    [Fact]
    public void AKeptSettingCountsAtOnce()
    {
        InOrder(Settings, "StoredSettings.OpensLastProfile = isOn;", "StoredSettings.RememberOfferAnswered = true;");
        InOrder(Settings, "StoredSettings.HardwareDecodingMode = ", "PlaybackClaims.RefreshVersionMatch();");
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
            Assert.DoesNotContain(change, Page + Titles + Accounts + Settings + Calls + Session);
    }

    /// <summary>The server's colours count once it is the open one, which Rust sees to before the app hears of the request.</summary>
    [Fact]
    public void AChosenServerBringsItsColours() => InOrder(Accounts, "case \"connect\":", "Page.TellLook(RustUi.AccentTextArgb(), ProfileAccent.Mark)");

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
