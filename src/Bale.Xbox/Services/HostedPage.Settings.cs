using System.Text.Json;
using Bale.Core;
using Bale.Core.Settings;
using Windows.UI.Core;

namespace Bale.Xbox.Services;

/// <summary>What Settings asks for: what this Xbox keeps, the account, and the connection to the server.</summary>
internal sealed partial class HostedPage
{
    private void OnSettingsRequest(string? what, JsonElement request, bool isCurrent)
    {
        if (!isCurrent || _client is not { } client) return;
        switch (what)
        {
            case "save_setting":
                SaveSetting(client, Text(request, "setting")!, Text(request, "value"));
                break;
            case "read_account":
                _ = ReadAccountAsync(client);
                break;
            case "read_connection":
                _ = ReadConnectionAsync(client);
                break;
            case "test_speed":
                _ = TestSpeedAsync();
                break;
            case "reset_learned_limit":
                _ = ResetLearnedLimitAsync(client);
                break;
        }
    }

    // ---- What this Xbox keeps

    private static OnThisXbox OnThisXboxOf(SiloClient client)
    {
        var usesXboxCaptions = client.SubtitleSettings.MatchDevice;
        return new(AppSettings.GetServerBranding(client.Server).ServerName ?? client.Server.Host,
            client.Server.GetLeftPart(UriPartial.Path), DeviceIdentity.Current().ClientVersion ?? string.Empty, Session.ProfileName,
            client.Account?.Username, AppSettings.AccountName, StoredSettings.OpensLastProfile, StoredSettings.HardwareDecodingMode,
            StoredSettings.SdrWhiteNits, usesXboxCaptions, usesXboxCaptions ? SystemCaptions.Read() : null,
            client.Settings.RememberedBufferingQuality, ProfileAccent.Override, ProfileAccent.Server, ConnectionSpeedService.Known(client));
    }

    private void SaveSetting(SiloClient client, string setting, string? value)
    {
        var isOn = value == "true";
        switch (setting)
        {
            case "buffering_quality_mode":
                if (BufferingQualityModes.FromWire(value) is { } mode) client.Settings.RememberBufferingQuality(mode);
                break;
            case "opens_last_profile":
                Keep(setting, () =>
                {
                    StoredSettings.OpensLastProfile = isOn;
                    StoredSettings.RememberOfferAnswered = true;
                }, () => OnOff(StoredSettings.OpensLastProfile));
                break;
            case "audiobooks":
                var showsAudiobooks = client.ProfileId is { } profile && TopMenuSettings.SetShowAudiobooks(client, profile, isOn);
                Page.TellSettingKept(setting, showsAudiobooks, OnOff(TopMenuSettings.ShowAudiobooks(client)));
                break;
            case "uses_xbox_captions":
                var followsXbox = client.SubtitleSettings.SetMatchDevice(isOn);
                var uses = client.SubtitleSettings.MatchDevice;
                // First, so that the sample changes once.
                if (uses) Page.TellCaptionStyle(SystemCaptions.Read());
                Page.TellSettingKept(setting, followsXbox, OnOff(uses));
                break;
            case "hardware_decoding":
                Keep(setting, () =>
                {
                    StoredSettings.HardwareDecodingMode = HardwareDecoding.FromStored(value);
                    PlaybackClaims.RefreshVersionMatch();
                }, () => StoredSettings.HardwareDecodingMode);
                break;
            case "sdr_white_nits":
                Keep(setting, () => StoredSettings.SdrWhiteNits = SdrBrightness.FromId(value), () => SdrBrightness.Id(StoredSettings.SdrWhiteNits));
                break;
            case "accent":
                Keep(setting, () => ProfileAccent.Save(value), () => ProfileAccent.Override);
                break;
        }
    }

    private static string OnOff(bool isOn) => isOn ? "true" : "false";

    /// <summary>Tells the page whether it was kept, and what counts now.</summary>
    private void Keep(string setting, Action save, Func<string?> read)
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
        Page.TellSettingKept(setting, isKept, read());
    }

    // ---- The connection

    /// <summary>Every test, read and change of the network.</summary>
    private void OnConnectionChanged() => _ = _element.Dispatcher.RunAsync(CoreDispatcherPriority.Normal, () =>
    {
        if (!_wasLeft && _client is { } client) TellConnection(client);
    });

    private void TellConnection(SiloClient client)
    {
        if (IsForViewer) Page.TellConnection(ConnectionSpeedService.Known(client));
    }

    private async Task ReadConnectionAsync(SiloClient client)
    {
        try { await ConnectionSpeedService.ReadAsync(client); }
        catch (Exception error) { Log.Error("Settings connection read", error); }
        TellConnection(client);
    }

    private async Task TestSpeedAsync()
    {
        ConnectionSpeedNotice? notice;
        try { notice = await ConnectionSpeedService.TestSpeedAsync(); }
        catch (Exception error)
        {
            Log.Error("Settings test speed", error);
            notice = new ConnectionSpeedNotice(ConnectionSpeedNoticeKind.Failed);
        }
        // The page on screen: the viewer can have left Settings and come again while the test ran.
        if (IsForViewer) PagesWindow.PageOnScreen?.Page.TellSpeedTested(notice);
    }

    private async Task ResetLearnedLimitAsync(SiloClient client)
    {
        bool isDone;
        try { isDone = await client.Playback.ResetLearnedLimitAsync(CancellationToken.None); }
        catch (Exception error)
        {
            Log.Error("Settings learned-limit reset", error);
            isDone = false;
        }
        if (IsForViewer) Page.TellLearnedLimitReset(isDone);
    }
}
