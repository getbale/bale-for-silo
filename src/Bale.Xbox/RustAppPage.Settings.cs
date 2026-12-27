using System.Text.Json;
using Bale.Core;
using Bale.Core.Settings;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.UI.Core;
using Windows.UI.Xaml;

namespace Bale.Xbox;

/// <summary>
/// What Settings asks for (host.rs's <c>Request</c>): what this Xbox keeps, the account, the connection to the server, the
/// pages behind its rows, signing out and a link.
/// </summary>
public sealed partial class RustAppPage
{
    // Made when first opened.
    private SignOutDialog? _signOut;
    private LinkQrDialog? _link;
    private bool _signingOut;
    private CancellationTokenSource? _accountRead;

    private void OnSettingsRequest(RustAppEntry entry, JsonElement request)
    {
        if (!entry.IsCurrent(Session.Client)) return;
        var client = entry.Client;
        switch (request.GetProperty("request").GetString())
        {
            case "save_setting":
                SaveSetting(entry, Text(request, "setting")!, Text(request, "value"));
                break;
            case "accounts" when !_signingOut:
                Frame.Navigate(typeof(ServerListPage));
                break;
            case "switch_profile":
                Session.SwitchProfile(Frame);
                break;
            case "home_sections":
                Frame.Navigate(typeof(RustAppPage), RustAppEntry.HomeSections(client));
                break;
            case "sign_out" when !_signingOut:
                ShowSignOut();
                break;
            case "link" when !_signingOut:
                ShowLink(request);
                break;
            case "read_account":
                _ = ReadAccountAsync(entry);
                break;
            case "read_connection":
                _ = ReadConnectionAsync(entry);
                break;
            case "test_speed":
                _ = TestSpeedAsync(entry);
                break;
            case "reset_learned_limit":
                _ = ResetLearnedLimitAsync(entry);
                break;
        }
    }

    // ---- What this Xbox keeps

    private static OnThisXbox OnThisXboxOf(SiloClient client)
    {
        var usesXboxCaptions = client.SubtitleSettings.MatchDevice;
        return new(AppSettings.GetServerBranding(client.Server).ServerName ?? client.Server.Host,
            client.Server.GetLeftPart(UriPartial.Path), DeviceIdentity.Current().ClientVersion ?? string.Empty, Session.ProfileName,
            client.Account?.Username, AppSettings.AccountName, AppSettings.OpenProfileAutomatically, AppSettings.HardwareDecodingMode,
            AppSettings.SdrWhiteNits, usesXboxCaptions, usesXboxCaptions ? SystemCaptions.Read() : null,
            client.Settings.RememberedBufferingQuality, ProfileAccent.Override, ProfileAccent.Server, ConnectionSpeedService.Known(client));
    }

    private static void SaveSetting(RustAppEntry entry, string setting, string? value)
    {
        var client = entry.Client;
        var isOn = value == "true";
        switch (setting)
        {
            case "buffering_quality_mode":
                if (BufferingQualityModes.FromWire(value) is { } mode) client.Settings.RememberBufferingQuality(mode);
                break;
            case "opens_last_profile":
                Keep(entry, setting, () =>
                {
                    AppSettings.OpenProfileAutomatically = isOn;
                    AppSettings.ProfileRememberOfferAnswered = true;
                }, () => OnOff(AppSettings.OpenProfileAutomatically));
                break;
            case "audiobooks":
                var showsAudiobooks = client.ProfileId is { } profile && TopMenuSettings.SetShowAudiobooks(client, profile, isOn);
                entry.Page.TellSettingKept(setting, showsAudiobooks, OnOff(TopMenuSettings.ShowAudiobooks(client)));
                break;
            case "uses_xbox_captions":
                var followsXbox = client.SubtitleSettings.SetMatchDevice(isOn);
                var uses = client.SubtitleSettings.MatchDevice;
                // First, so that the sample changes once.
                if (uses) entry.Page.TellCaptionStyle(SystemCaptions.Read());
                entry.Page.TellSettingKept(setting, followsXbox, OnOff(uses));
                break;
            case "hardware_decoding":
                Keep(entry, setting, () =>
                {
                    AppSettings.HardwareDecodingMode = HardwareDecoding.FromStored(value);
                    PlaybackClaims.RefreshVersionMatch();
                }, () => AppSettings.HardwareDecodingMode);
                break;
            case "sdr_white_nits":
                Keep(entry, setting, () => AppSettings.SdrWhiteNits = SdrBrightness.FromId(value), () => SdrBrightness.Id(AppSettings.SdrWhiteNits));
                break;
            case "accent":
                Keep(entry, setting, () => ProfileAccent.Save(value), () => ProfileAccent.Override);
                break;
        }
    }

    private static string OnOff(bool isOn) => isOn ? "true" : "false";

    /// <summary>Tells the page whether it was kept, and what counts now.</summary>
    private static void Keep(RustAppEntry entry, string setting, Action save, Func<string?> read)
    {
        var isKept = true;
        try
        {
            save();
        }
        catch (Exception error)
        {
            Log.Error("Settings: keep " + setting, error);
            isKept = false;
        }
        entry.Page.TellSettingKept(setting, isKept, read());
    }

    // ---- The account and the connection

    /// <summary>The page left the screen, and the answer with it.</summary>
    private void LeaveSettings()
    {
        _accountRead?.Cancel();
        ConnectionSpeedService.Changed -= OnConnectionChanged;
    }

    private async Task ReadAccountAsync(RustAppEntry entry)
    {
        using var read = new CancellationTokenSource();
        _accountRead = read;
        try
        {
            await entry.Client.GetAccountAsync(read.Token);
            if (!read.IsCancellationRequested && entry.IsCurrent(Session.Client)) entry.Page.TellAccount(entry.Client.Account?.Username);
        }
        catch (OperationCanceledException) when (read.IsCancellationRequested) { }
        catch (Exception error) { Log.Error("Settings account", error); }
        finally { if (ReferenceEquals(_accountRead, read)) _accountRead = null; }
    }

    /// <summary>Until the page leaves the screen it hears of every test, read and change of the network.</summary>
    private void FollowConnection() => ConnectionSpeedService.Changed += OnConnectionChanged;

    private void OnConnectionChanged() => _ = Dispatcher.RunAsync(CoreDispatcherPriority.Normal, () =>
    {
        if (_entry is { Kind: RustAppEntry.SettingsKind } entry && _rust is not null) TellConnection(entry);
    });

    private static void TellConnection(RustAppEntry entry)
    {
        if (entry.IsCurrent(Session.Client)) entry.Page.TellConnection(ConnectionSpeedService.Known(entry.Client));
    }

    private static async Task ReadConnectionAsync(RustAppEntry entry)
    {
        try { await ConnectionSpeedService.ReadAsync(entry.Client); }
        catch (Exception error) { Log.Error("Settings connection read", error); }
        TellConnection(entry);
    }

    private static async Task TestSpeedAsync(RustAppEntry entry)
    {
        ConnectionSpeedNotice? notice;
        try { notice = await ConnectionSpeedService.TestSpeedAsync(); }
        catch (Exception error)
        {
            Log.Error("Settings test speed", error);
            notice = new ConnectionSpeedNotice(ConnectionSpeedNoticeKind.Failed);
        }
        // The page on screen: the viewer can have left Settings and come again while the test ran.
        if (entry.IsCurrent(Session.Client)) RustUi.Current?.App?.TellSpeedTested(notice);
    }

    private static async Task ResetLearnedLimitAsync(RustAppEntry entry)
    {
        bool isDone;
        try { isDone = await entry.Client.Playback.ResetLearnedLimitAsync(CancellationToken.None); }
        catch (Exception error)
        {
            Log.Error("Settings learned-limit reset", error);
            isDone = false;
        }
        if (entry.IsCurrent(Session.Client)) entry.Page.TellLearnedLimitReset(isDone);
    }

    // ---- Signing out and a link

    private bool SettingsPromptIsOpen => _signOut?.IsOpen == true || _link?.IsOpen == true;

    private bool DismissSettingsPrompt() => _signOut?.Dismiss() == true || _link?.Dismiss() == true;

    private void HideSettingsPrompts()
    {
        _signOut?.Hide();
        _link?.Hide();
    }

    private void ShowSignOut()
    {
        if (_signOut is null)
        {
            _signOut = new SignOutDialog();
            _signOut.SignOutRequested += OnSignOutRequested;
            _signOut.Dismissed += RestoreFocus;
            Root.Children.Add(_signOut);
        }
        _signOut.Show();
    }

    private async void OnSignOutRequested(bool removeServer)
    {
        if (_signingOut || _entry is not { } entry || !entry.IsCurrent(Session.Client)) return;
        _signingOut = true;
        await Session.SignOutAsync(removeServer);
        if (!ReferenceEquals(Frame?.Content, this) || Session.Client is not null) return;
        if (MainPage.TryOpenSaved(Frame)) return;
        Frame.Navigate(typeof(MainPage));
        Frame.BackStack.Clear();
    }

    private void ShowLink(JsonElement request)
    {
        if (_link is null)
        {
            _link = new LinkQrDialog();
            // Focus is back on the page before the dialog is gone.
            _link.Dismissing += () => Host.Focus(FocusState.Programmatic);
            Root.Children.Add(_link);
        }
        if (!_link.IsOpen) _link.Show(Text(request, "title")!, Text(request, "text")!, Text(request, "address")!, Text(request, "code")!);
    }
}
