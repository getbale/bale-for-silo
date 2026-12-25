using Bale.Core.Layout;
using Bale.Core.Settings;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;

namespace Bale.Xbox;

public sealed partial class SettingsPage
{
    // Shared values and row identities for the settings handlers. The frame supplies every visible row.
    private readonly Button AccountButton = new();
    private readonly TextBlock AccountName = new();
    private readonly Button SignOutButton = new();
    private readonly SettingsValueRow ProfileSelectionButton = new() { Label = "Profile Selection" };
    private readonly SettingsValueRow HomeSectionsButton = new() { Label = "Home Sections" };
    private readonly SettingsValueRow ShowAudiobooksButton = new() { Label = "Show Audiobooks" };
    private readonly TextBlock SettingsError = new() { Visibility = Visibility.Collapsed };
    private readonly SettingsValueRow BufferingQualityButton = new() { Visibility = Visibility.Collapsed };
    private readonly SettingsValueRow LearnedLimitButton = new() { Visibility = Visibility.Collapsed };
    private readonly TextBlock LearnedLimitError = new() { Visibility = Visibility.Collapsed };
    private readonly StackPanel ConnectionGroup = new() { Visibility = Visibility.Collapsed };
    private readonly SettingsValueRow ConnectionSpeedButton = new();
    private readonly Border ConnectionSpeedInfoRow = new() { Visibility = Visibility.Collapsed };
    private readonly TextBlock ConnectionSkipped = new() { Visibility = Visibility.Collapsed };
    private readonly TextBlock ConnectionSpeedLine = new() { Visibility = Visibility.Collapsed };
    private readonly TextBlock ConnectionNotice = new() { Visibility = Visibility.Collapsed };
    private readonly TextBlock ConnectionBudget = new() { Visibility = Visibility.Collapsed };
    private readonly SettingsValueRow NextEpisodeButton = new();
    private readonly SettingsValueRow NextUpButton = new();
    private readonly SettingsValueRow IntroSkipButton = new();
    private readonly SettingsValueRow SkipCreditsButton = new() { Label = "Skip Credits" };
    private readonly SettingsValueRow HardwareDecodingButton = new();
    private readonly SettingsValueRow SdrBrightnessButton = new() { Label = "SDR Brightness" };
    private readonly TextBlock PlaybackError = new() { Visibility = Visibility.Collapsed };
    private readonly TextBlock AudioError = new() { Visibility = Visibility.Collapsed };
    private readonly SettingsValueRow SubtitleLanguageButton = new() { Label = "Language", Tag = "Language" };
    private readonly SettingsValueRow SubtitleModeButton = new() { Label = "Behavior", Tag = "Behavior" };
    private readonly SettingsValueRow ForcedSubtitlesButton = new() { Label = "Show Forced Subtitles" };
    private readonly SettingsValueRow MatchDeviceButton = new() { Label = "Use Device Settings" };
    private readonly SettingsValueRow DeviceOnlyButton = new() { Label = "Only on This Device" };
    private readonly SettingsValueRow FontSizeButton = new() { Label = "Font Size", Tag = "FontSize" };
    private readonly SettingsValueRow FontFamilyButton = new() { Label = "Font Family", Tag = "FontFamily" };
    private readonly SettingsValueRow FontColorButton = new() { Label = "Font Color", Tag = "FontColor" };
    private readonly SettingsValueRow TextOpacityButton = new() { Label = "Text Opacity", Tag = "TextOpacity", Visibility = Visibility.Collapsed };
    private readonly SettingsValueRow TextOutlineButton = new() { Label = "Text Outline" };
    private readonly SettingsValueRow OutlineColorButton = new() { Label = "Outline Color", Tag = "OutlineColor" };
    private readonly SettingsValueRow BackgroundStyleButton = new() { Label = "Background Style", Tag = "BackgroundStyle" };
    private readonly SettingsValueRow BackgroundOpacityButton = new() { Label = "Background Opacity", Tag = "BackgroundOpacity" };
    private readonly SettingsValueRow BackgroundColorButton = new() { Label = "Background Color", Tag = "BackgroundColor" };
    private readonly SettingsValueRow PositionButton = new() { Label = "Position", Tag = "Position" };
    private readonly Button ResetAppearanceButton = new();
    private readonly TextBlock SubtitlesError = new() { Visibility = Visibility.Collapsed };
    private readonly TextBlock ServerName = new();
    private readonly TextBlock ServerAddress = new();
    private readonly SettingsValueRow AccountsButton = new() { Label = "Accounts" };
    private readonly TextBlock AppVersion = new();
    private readonly SettingsValueRow PrivacyPolicyButton = new() { Label = "Privacy Policy" };
    private readonly SettingsValueRow LicensesButton = new() { Label = "Licenses" };

    private readonly Dictionary<Control, RowV2> _sourceRows = [];
    private bool _speedResetV2;
    // The look the sample line shows (the Rust page draws it from this).
    private SubtitleAppearance? _sampleLookV2;

    private void BuildRowsV2()
    {
        var account = CategoryV2.Account;
        var playback = CategoryV2.Playback;
        var audio = CategoryV2.Audio;
        var subtitles = CategoryV2.Subtitles;
        var appearance = CategoryV2.Appearance;
        var about = CategoryV2.About;

        Add(account, SettingsTextV2.Server, RowKindV2.Info, value: () => ServerName.Text + " · " + ServerAddress.Text);
        Add(account, SettingsTextV2.Accounts, RowKindV2.Panel, AccountsButton, () => OnAccountsClick(AccountsButton, new()));
        Add(account, SettingsTextV2.Profile, RowKindV2.Panel, AccountButton, () => OnAccountClick(AccountButton, new()), () => AccountName.Text);
        AddValueRow(account, SettingsTextV2.ProfileLaunch, ProfileSelectionButton, OnProfileSelectionClick);
        Add(account, SettingsTextV2.SignOut, RowKindV2.Destructive, SignOutButton, () => OnSignOutClick(SignOutButton, new()));

        AddHeaderV2(playback, SettingsTextV2.Quality, () => BufferingQualityButton.Visibility == Visibility.Visible ||
            LearnedLimitButton.Visibility == Visibility.Visible || _speedResetV2);
        AddValueRow(playback, SettingsTextV2.BufferingQuality, BufferingQualityButton, OnBufferingQualityClick, visible: () => BufferingQualityButton.Visibility);
        AddValueRow(playback, SettingsTextV2.ResetSpeed, LearnedLimitButton, OnLearnedLimitResetClick, RowKindV2.Action,
            visible: () => LearnedLimitButton.Visibility, value: () => LearnedLimitButton.Label);
        AddResult(playback, () => _speedResetV2 ? (SettingsTextV2.SpeedResetResult, Visibility.Visible) :
            (LearnedLimitError.Text, LearnedLimitError.Visibility));

        AddHeaderV2(playback, SettingsTextV2.Connection, () => ConnectionGroup.Visibility == Visibility.Visible);
        AddValueRow(playback, SettingsTextV2.TestSpeed, ConnectionSpeedButton, OnTestSpeedClick, RowKindV2.Action,
            value: () => string.Empty, visible: () => ConnectionSpeedButton.Visibility);
        Add(playback, SettingsTextV2.TestSpeed, RowKindV2.Info, value: () => ConnectionSkipped.Text,
            visible: () => ConnectionSpeedInfoRow.Visibility);
        AddResult(playback, () => (ConnectionSettings.Testing, Shown(_testing)));
        foreach (var result in new[] { ConnectionSpeedLine, ConnectionNotice, ConnectionBudget })
            AddResult(playback, () => (result.Text, result.Visibility));

        AddHeaderV2(playback, SettingsTextV2.Video);
        AddValueRow(playback, SettingsTextV2.HardwareDecoding, HardwareDecodingButton, OnHardwareDecodingClick);
        AddValueRow(playback, SettingsTextV2.SdrBrightness, SdrBrightnessButton, OnSdrBrightnessClick);

        AddHeaderV2(playback, SettingsTextV2.Episodes);
        AddValueRow(playback, SettingsTextV2.NextEpisode, NextEpisodeButton, OnNextEpisodeClick,
            value: () => NextEpisode.DeviceOverride ? NextEpisodeChoices.Label(NextEpisode.Mode)
                : SettingsTextV2.ProfileSetting + " · " + NextEpisodeChoices.Label(NextEpisode.Mode),
            description: () => SettingsTextV2.NextEpisodeDescription(NextEpisode.OffersOff));
        AddValueRow(playback, SettingsTextV2.NextUp, NextUpButton, OnNextUpClick,
            lockReason: () => NextEpisode.Mode == NextEpisodeMode.Off ? SettingsTextV2.NextUpLock : null);
        AddValueRow(playback, SettingsTextV2.SkipIntros, IntroSkipButton, OnIntroSkipClick);
        AddBooleanPicker(SettingsTextV2.SkipCredits, SkipCreditsButton, () => _client?.Settings.AutoSkipCredits ?? new BooleanSetting(false),
            (client, id) => ChangeEpisodeSettingAsync(client, SettingsTextV2.SkipCredits, () => id == SettingsChoice.UseProfileId
                ? client.Settings.UseProfileAutoSkipCreditsAsync() : client.Settings.SetAutoSkipCreditsAsync(id == "on")));
        AddResult(playback, () => (PlaybackError.Text, PlaybackError.Visibility));

        Add(audio, SettingsTextV2.AudioLanguage, RowKindV2.Panel, select: ShowAudioLanguageV2,
            value: () => _client?.Settings.AudioLanguage is { DeviceOverride: true } own
                ? SettingsLanguages.AudioLabel(own.Language) : SettingsTextV2.ProfileSetting,
            description: () => SettingsTextV2.AudioLanguageDescription(_client?.Settings.AudioLanguage.OffersOriginal == true));
        AddResult(audio, () => (AudioError.Text, AudioError.Visibility));

        AddValueRow(subtitles, SettingsTextV2.SubtitleMode, SubtitleModeButton, OnSubtitlePickerClick);
        AddValueRow(subtitles, SettingsTextV2.SubtitleLanguage, SubtitleLanguageButton, OnSubtitlePickerClick);
        AddValueRow(subtitles, SettingsTextV2.ForcedSubtitles, ForcedSubtitlesButton, OnForcedSubtitlesClick, RowKindV2.Toggle);
        AddHeaderV2(subtitles, SettingsTextV2.Look);
        _linesV2[subtitles].Add(new LineV2(Sample: true));
        AddValueRow(subtitles, SettingsTextV2.XboxCaptions, MatchDeviceButton, OnMatchDeviceClick, RowKindV2.Toggle);
        AddValueRow(subtitles, SettingsTextV2.DeviceOnly, DeviceOnlyButton, OnDeviceOnlyClick, RowKindV2.Toggle, lockReason: CaptionLock);
        AddValueRow(subtitles, SettingsTextV2.FontSize, FontSizeButton, OnSubtitlePickerClick, lockReason: CaptionLock);
        AddValueRow(subtitles, SettingsTextV2.Font, FontFamilyButton, OnSubtitlePickerClick, lockReason: CaptionLock);
        AddValueRow(subtitles, SettingsTextV2.Colour, FontColorButton, OnSubtitlePickerClick, lockReason: CaptionLock);
        AddValueRow(subtitles, SettingsTextV2.Opacity, TextOpacityButton, OnSubtitlePickerClick, lockReason: CaptionLock,
            visible: () => TextOpacityButton.Visibility);
        AddValueRow(subtitles, SettingsTextV2.Outline, TextOutlineButton, OnTextOutlineClick, RowKindV2.Toggle, lockReason: CaptionLock);
        AddValueRow(subtitles, SettingsTextV2.OutlineColour, OutlineColorButton, OnSubtitlePickerClick, lockReason: CaptionLock);
        AddValueRow(subtitles, SettingsTextV2.BackgroundStyle, BackgroundStyleButton, OnSubtitlePickerClick, lockReason: CaptionLock);
        AddValueRow(subtitles, SettingsTextV2.BackgroundOpacity, BackgroundOpacityButton, OnSubtitlePickerClick, lockReason: CaptionLock);
        AddValueRow(subtitles, SettingsTextV2.BackgroundColour, BackgroundColorButton, OnSubtitlePickerClick, lockReason: CaptionLock);
        AddValueRow(subtitles, SettingsTextV2.Position, PositionButton, OnSubtitlePickerClick, lockReason: CaptionLock);
        Add(subtitles, SettingsTextV2.ResetLook, RowKindV2.Destructive, ResetAppearanceButton, () => OnResetAppearanceClick(ResetAppearanceButton, new()));
        AddResult(subtitles, () => (SubtitlesError.Text, SubtitlesError.Visibility));

        Add(appearance, SettingsTextV2.Accent, RowKindV2.Panel, select: ShowAccentV2, value: () =>
        {
            int index = SettingsAccent.SelectedSwatch(ProfileAccent.Override);
            return index == 0 ? SettingsTextV2.ServerAccent :
                index <= SettingsAccent.Presets.Count ? SettingsAccent.Presets[index - 1] : SettingsTextV2.Custom;
        });
        AddValueRow(appearance, SettingsTextV2.HomeSections, HomeSectionsButton, OnHomeSectionsClick);
        AddHeaderV2(appearance, SettingsTextV2.TopMenu);
        AddValueRow(appearance, SettingsTextV2.Audiobooks, ShowAudiobooksButton, OnShowAudiobooksClick, RowKindV2.Toggle);
        AddResult(appearance, () => (SettingsError.Text, SettingsError.Visibility));

        Add(about, SettingsTextV2.Version, RowKindV2.Info, value: () => AppVersion.Text);
        Add(about, SettingsTextV2.Privacy, RowKindV2.Panel, PrivacyPolicyButton, () => OnPrivacyPolicyClick(PrivacyPolicyButton, new()));
        Add(about, SettingsTextV2.Licences, RowKindV2.Panel, LicensesButton, () => OnLicensesClick(LicensesButton, new()));

        string? CaptionLock() => _client?.SubtitleSettings.MatchDevice == true ? SettingsTextV2.CaptionLock : null;
    }

    private void AddHeaderV2(CategoryV2 category, string title, Func<bool>? shown = null) =>
        _linesV2[category].Add(new LineV2(Header: title.ToUpperInvariant(), HeaderShown: shown));

    private RowV2 Add(CategoryV2 category, string title, RowKindV2 kind, Control? source = null, Action? select = null,
        Func<string>? value = null, Func<Visibility>? visible = null, Func<string?>? lockReason = null, Func<string>? description = null)
    {
        if (description is null)
        {
            var text = SettingsTextV2.Description(title);
            description = () => text;
        }
        RowV2? row = null;
        row = new RowV2(title, description, kind, () => value?.Invoke() ?? string.Empty,
            () => (visible?.Invoke() ?? Visibility.Visible) == Visibility.Visible, lockReason, () =>
            {
                // A locked row says why and does nothing, as the XAML row did.
                if (OwnsSettings && row!.LockReason is null) select?.Invoke();
            });
        if (source is not null) _sourceRows.Add(source, row);
        _linesV2[category].Add(new LineV2(Row: row));
        return row;
    }

    private void AddValueRow(CategoryV2 category, string title, SettingsValueRow source, Action<object, RoutedEventArgs> select,
        RowKindV2 kind = RowKindV2.Panel, Func<string>? value = null, Func<Visibility>? visible = null,
        Func<string?>? lockReason = null, Func<string>? description = null) =>
        Add(category, title, kind, source, () => select(source, new RoutedEventArgs()), value ?? (() => source.Value), visible, lockReason,
            description);

    private void AddResult(CategoryV2 category, Func<(string Text, Visibility Visibility)> result) =>
        _linesV2[category].Add(new LineV2(Result: () =>
        {
            var (text, visibility) = result();
            return (text, visibility == Visibility.Visible);
        }));

    /// <summary>Sends the lines as they are now; a focused row that went away gives focus to the first row, or its category.</summary>
    private void RefreshRowsV2()
    {
        SendRust();
        if (RowOf(_returnTarget) is { Visible: false })
            FocusTarget((object?)VisibleRowsIn(_categoryV2).FirstOrDefault() ?? _categoryV2);
    }

    private void AddBooleanPicker(string title, Control source, Func<BooleanSetting> read, Func<Bale.Core.SiloClient, string, Task> save)
    {
        Add(CategoryV2.Playback, title, RowKindV2.Panel, source, () =>
        {
            if (_client is not { } client) return;
            var current = read();
            var id = current.DeviceOverride ? current.Value ? "on" : "off" : SettingsChoice.UseProfileId;
            SettingsChoice[] choices = [SettingsChoice.UseProfile, new("on", SettingsTextV2.On), new("off", SettingsTextV2.Off)];
            OpenRustChoice(new(title, choices, id), async chosen => await save(client, chosen), null);
        }, () =>
        {
            var current = read();
            return current.DeviceOverride ? OnOff(current.Value) : SettingsTextV2.ProfileSetting + " · " + OnOff(current.Value);
        });
    }

    private void ShowAudioLanguageV2()
    {
        if (_client is not { } client) return;
        var setting = client.Settings.AudioLanguage;
        var own = setting.DeviceOverride ? setting.Language : null;
        SettingsChoice[] choices = [new(SettingsChoice.UseProfileId, SettingsTextV2.ProfileSetting),
            .. SettingsLanguages.AudioOptions(own, client.Settings.AudioLanguageSuggestions, setting.OffersOriginal)];
        OpenRustChoice(new(SettingsTextV2.AudioLanguage, choices, own is null ? SettingsChoice.UseProfileId : SettingsLanguages.AudioId(own)),
            async id => await ChangeAudioLanguageAsync(client, id), null);
    }

    /// <summary>A language stores this Xbox's own value (profile_device); "Use profile setting" deletes it and rereads.</summary>
    private async Task ChangeAudioLanguageAsync(Bale.Core.SiloClient client, string id)
    {
        if (_audioBusy) return;
        _audioBusy = true;
        // A read that started before this write must not land after it with the old value.
        _autoPlayRead?.Cancel();
        var profileId = _profileId;
        var saved = false;
        try
        {
            await (id == SettingsChoice.UseProfileId
                ? client.Settings.UseProfileAudioLanguageAsync() : client.Settings.SetAudioLanguageAsync(id));
            saved = true;
        }
        catch (Exception error) { Log.Error("Settings audio language write", error); }
        finally { _audioBusy = false; }
        // The server's choice of track stands in every title that was read before.
        client.Detail.ForgetAll();
        if (!OwnsSettings || client.ProfileId != profileId) return;
        AudioError.Text = "Bale couldn’t save Audio language on the server. Try again.";
        AudioError.Visibility = saved ? Visibility.Collapsed : Visibility.Visible;
        RefreshRowsV2();
    }
}
