using static Bale.Core.Tests.XboxSource;

namespace Bale.Core.Tests;

/// <summary>What the app does for the pages that Rust draws, which have their own tests in native/bale-app.</summary>
public sealed class HostedPageWiringTests
{
    private static readonly string Page = Read("Services/HostedPage.cs");
    private static readonly string Titles = Read("Services/HostedPage.Titles.cs");
    private static readonly string Profiles = Read("Services/HostedPage.Profiles.cs");
    private static readonly string Accounts = Read("Services/HostedPage.Accounts.cs");
    private static readonly string Settings = Read("Services/HostedPage.Settings.cs");
    private static readonly string Calls = Read("Services/PagesWindow.Calls.cs");
    private static readonly string Session = Read("Services/Session.cs");

    /// <summary>host.rs's requests that reach the host; the others are Rust's own (navigation, or what is over a page).</summary>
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
    [InlineData("profile_count")]
    [InlineData("profile_saved")]
    [InlineData("profile_deleted")]
    [InlineData("read_account")]
    [InlineData("read_connection")]
    [InlineData("test_speed")]
    [InlineData("reset_learned_limit")]
    [InlineData("read_profile_counts")]
    [InlineData("forget_server")]
    [InlineData("connect")]
    [InlineData("keep_branding")]
    [InlineData("qr_code")]
    public void EveryRequestIsAnswered(string request) =>
        Assert.Contains($"case \"{request}\"", Page + Titles + Profiles + Accounts + Settings);

    // ---- On screen, and for whom

    /// <summary>bale_ui still asks and answers while the page fades out, and a title to play may only be here by then.</summary>
    [Fact]
    public void APageThatWasLeftOpensNothing()
    {
        InOrder(Method(Page, "internal void OnRequest("), "if (isOnScreen && isCurrent) OnShellRequest(", "if (OnReadingRequest(",
            "if (isOnScreen && isCurrent && OnTitleRequest(", "OnSavedRequest(what, request, isOnScreen);", "OnSettingsRequest(what, request, isCurrent);",
            "else if (isOnScreen && isCurrent && !_isSample) OnProfileRequest(");
        InOrder(Method(Titles, "internal async Task LoadPlayAsync("), "await CardPlayback.RequestAsync(client, contentId, library);",
            "if (_wasLeft || !IsForViewer) return;", "PagesWindow.Prepare(request);", "WindowEvent.PlayReady(Page.Id)");
        InOrder(Method(Accounts, "private void OnSavedRequest("), "if (!isOnScreen) return;", "switch (");
        InOrder(Method(Settings, "private void OnSettingsRequest("), "if (!isCurrent", "return;", "switch (");
    }

    /// <summary>What the page follows ends with it. The rest of its visit is Rust's (native/bale-native/src/app_abi/run.rs).</summary>
    [Fact]
    public void NothingOfThePageOutlastsIt() => InOrder(Method(Page, "internal void Close()"), "_wasLeft = true;", "LeaveSaved();",
        "ConnectionSpeedService.Changed -= OnConnectionChanged;", "AppSession.Heard -= OnSessionNews;", "_countsRead?.Cancel();",
        "_accountRead?.Cancel();", "_rest?.Stop();");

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

    // ---- Sign-in

    /// <summary>
    /// A saved login is not sent, and not even read, before the viewer agreed to a server without encryption: Rust doesn't open
    /// such an account (native/bale-core/src/app_session/tests/start.rs).
    /// </summary>
    [Fact]
    public void ASavedLoginWaitsForTheConsent()
    {
        InOrder(Method(Calls, "private static byte[] OpenSaved("), "AppSession.OpenSaved(server) is not { } account) return WindowAnswer.NotDone;",
            "Session.Restore(account);", "return WindowAnswer.Done();");
        InOrder(Method(Session, "public static void Connect("), "RequiresHttpApproval(server)) throw", "Disconnect();", "new SiloClient(server",
            "client.BecomeOpen();");
        InOrder(Method(Accounts, "private void ConnectTo("), "servers.RequiresHttpApproval(server)) return;", "Session.Connect(server);");
        // Only when the window asks for it, which is after the viewer agreed (native/bale-app/src/navigation/tests/sign_in.rs).
        Assert.Single((Page + Accounts + Calls + Session).Split(".ApproveHttp(")[1..]);
    }

    /// <summary>A list that can't be read stays as it is, and so do the logins in the vault: the page gets no list at all.</summary>
    [Fact]
    public void AListThatCantBeReadIsNotReplaced()
    {
        InOrder(Method(Calls, "private static byte[] OpenPage("), "try", "AppSession.OpenPage(DeviceIdentity.Current());", "Connection route=",
            "if (opens.Page == AppOpens.Account) Session.Restore(opens);", "catch (Exception ex)", "return WindowAnswer.Failed;");
        InOrder(Method(Accounts, "internal static SavedServerRegistry? ServersOf("), "try { return AppSettings.Servers; }", "return null;");
    }

    /// <summary>
    /// The login itself stays in Rust, which keeps it for the open server only and once (native/bale-core/src/app_session/tests/client.rs):
    /// the app hears a number for it.
    /// </summary>
    [Fact]
    public void ALoginNeverComesToTheApp()
    {
        InOrder(Method(Calls, "private static byte[] KeepLogin("), "Session.Client ?? throw", "client.KeepSignIn(ticket);", "catch (Exception error)",
            "return WindowAnswer.Failed;", "return WindowAnswer.Done();");
        Assert.DoesNotContain("token", Calls, StringComparison.OrdinalIgnoreCase);
        Assert.DoesNotContain("error.Message", Accounts + Calls, StringComparison.Ordinal);
    }

    // ---- The profile

    [Fact]
    public void ASwitchStartsOnTheProfileThatWasOpen() =>
        // The switch closes the profile first, so nothing saved names it any more (tvOS: defaultPickerFocus).
        Assert.Contains("client.ProfileId ?? AppSettings.ProfileId ?? _closedProfile", Profiles);

    [Fact]
    public void ADeletedProfileIsForgotten() => InOrder(Method(Session, "public static void ForgetDeletedProfile("), "if (client.ProfileId == id)",
        "client.UseProfile(null);", "ShowAs(null, null);", "AppSession.ForgetProfile(id);", "Persist();");

    /// <summary>
    /// What Rust knows of the profiles, and who manages them, is one account's. Rust forgets it with the login
    /// (native/bale-core/src/sign_in/tests), and the app when it closes the client.
    /// </summary>
    [Fact]
    public void AClosedClientForgetsTheHousehold()
    {
        var client = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "SiloClient.cs.txt"));
        InOrder(Method(client, "public void Dispose()"), "_native.ForgetHousehold();", "_native.Dispose();");
    }

    /// <summary>Its digits are for the page alone, and the proof of it for the session.</summary>
    [Fact]
    public void ThePinIsNeverLogged() => Assert.DoesNotContain("Log.", Method(Session, "public static void OpenProfile("));

    // ---- The debug server's made-up servers, accounts and profiles

    [Fact]
    public void APreviewChangesOnlyItsOwnList()
    {
        InOrder(Method(Calls, "private static byte[] SwitchAccount("), "if (Is(call, \"is_sample\")) servers.ActivateAccount(server, account);",
            "else Session.SwitchAccount(server, account);");
        InOrder(Method(Calls, "private static async Task SignOutAccountAsync("), "if (Is(call, \"is_sample\")) servers.RemoveAccount(id, removesServer);",
            "else", "Session.SignOutAccountAsync(");
        InOrder(Method(Calls, "private static byte[] RemoveServer("), "if (!Is(call, \"is_sample\")) return WindowAnswer.Removed(Session.RemoveServer(id));",
            "Saved(call)!.Remove(id);");
        InOrder(Method(Calls, "private static byte[] SaveServer("), "if (Is(call, \"is_sample\")) Saved(call)!.AddAndActivate(address, name, id);",
            "else Session.ActivateServer(address, name, id);");
        foreach (var request in new[] { "connect", "keep_branding" }) Assert.Contains($"case \"{request}\" when !_isSample:", Accounts);
        Assert.Contains("isOnScreen && isCurrent && !_isSample) OnProfileRequest(", Page);
        // A preview's list reads made-up numbers (native/bale-core/src/app_session/preview.rs).
        InOrder(Accounts, "case \"read_profile_counts\" when _followed is { } servers:", "servers.ReadProfileCounts(read.Token)");
    }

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
            "HostedPage.Preview = new ConnectionPreview();", "PagesWindow.Tell(");
        foreach (var (path, sample) in new[]
        {
            ("/show/server", "Address"), ("/show/server/http-warning", "Consent"), ("/show/server/discovery", "Nearby"),
            ("/show/login/expired", "Expired"), ("/show/login/password", "Password"), ("_", "Code"),
        }) Assert.Contains((path == "_" ? "_" : $"\"{path}\"") + $" => WindowEvent.DebugSignInPreview(SignInSample.{sample}),", show);
        Assert.DoesNotContain("Session.", show);
        Assert.DoesNotContain("AppSettings.", show);
        InOrder(Accounts, "#if DEBUG_SERVER", "ConnectionPreview Preview", "#endif", "#if DEBUG_SERVER", "if (isSample) return Preview.Servers;", "#endif");
        var script = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "bale-debug.sh"));
        foreach (var route in new[] { "profiles manage", "profile create", "profile edit", "profile picture", "profile pin" })
            Assert.Contains($"\"{route}\") route={route.Replace(' ', '/')} ;;", script);
    }
}
