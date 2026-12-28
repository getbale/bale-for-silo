using System.Text.Json;
using Bale.Core;
using Bale.Core.Settings;

namespace Bale.Xbox.Services;

/// <summary>What Settings asks for: what this Xbox keeps.</summary>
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
        }
    }

    // ---- What this Xbox keeps

    private static OnThisXbox OnThisXboxOf(SiloClient client)
    {
        var usesXboxCaptions = client.SubtitleSettings.MatchDevice;
        return new(DeviceIdentity.Current().ClientVersion ?? string.Empty, StoredSettings.OpensLastProfile, StoredSettings.HardwareDecodingMode,
            StoredSettings.SdrWhiteNits, usesXboxCaptions, usesXboxCaptions ? SystemCaptions.Read() : null,
            client.Settings.RememberedBufferingQuality, ProfileAccent.Override, ProfileAccent.Server);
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
}
