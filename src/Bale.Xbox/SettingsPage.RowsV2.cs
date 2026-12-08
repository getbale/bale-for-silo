using Bale.Core.Layout;
using Bale.Core.Settings;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Media;

namespace Bale.Xbox;

public sealed partial class SettingsPage
{
    private readonly Dictionary<Control, RowV2> _legacyRowsV2 = [];
    private readonly List<Action> _refreshRowsV2 = [];
    private Grid? _frameV2;
    private bool _speedResetV2;
    private Action<SubtitleAppearance>? _updateSampleV2;
    private bool UsingSettingsV2 => _frameV2?.Visibility == Visibility.Visible;

    private void SetLayoutV2()
    {
        if (LayoutV2.Enabled && _frameV2 is null)
        {
            BuildFrameV2();
            BuildRowsV2();
        }

        if (_frameV2 is not { } frame) return;
        frame.Visibility = Shown(LayoutV2.Enabled);
        SettingsContent.Visibility = Shown(!LayoutV2.Enabled);
        Root.Background = LayoutV2.Enabled ? BrushV2(LayoutColors.PageBackground) : null;
    }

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
        Legacy(account, SettingsTextV2.ProfileLaunch, ProfileSelectionButton, OnProfileSelectionClick);
        Add(account, SettingsTextV2.SignOut, RowKindV2.Destructive, SignOutButton, () => OnSignOutClick(SignOutButton, new()));

        var quality = _panesV2[playback];
        AddHeaderV2(playback, SettingsTextV2.Quality);
        var qualityHeader = (FrameworkElement)quality.Children[^1];
        Legacy(playback, SettingsTextV2.BufferingQuality, BufferingQualityButton, OnBufferingQualityClick, visible: () => BufferingQualityButton.Visibility);
        Legacy(playback, SettingsTextV2.ResetSpeed, LearnedLimitButton, OnLearnedLimitResetClick, RowKindV2.Action,
            visible: () => LearnedLimitButton.Visibility, value: () => LearnedLimitButton.Label);
        AddResult(playback, () => _speedResetV2 ? (SettingsTextV2.SpeedResetResult, Visibility.Visible) :
            (LearnedLimitError.Text, LearnedLimitError.Visibility));
        _refreshRowsV2.Add(() => qualityHeader.Visibility = Shown(BufferingQualityButton.Visibility == Visibility.Visible ||
            LearnedLimitButton.Visibility == Visibility.Visible || _speedResetV2));

        AddHeaderV2(playback, SettingsTextV2.Connection);
        var connectionHeader = (FrameworkElement)quality.Children[^1];
        Legacy(playback, SettingsTextV2.TestSpeed, ConnectionSpeedButton, OnTestSpeedClick, RowKindV2.Action,
            value: () => string.Empty, visible: () => ConnectionSpeedButton.Visibility);
        Add(playback, SettingsTextV2.TestSpeed, RowKindV2.Info, value: () => ConnectionSkipped.Text,
            visible: () => ConnectionSpeedInfoRow.Visibility);
        AddResult(playback, () => (ConnectionSettings.Testing, Shown(_testing)));
        foreach (var result in new[] { ConnectionSpeedLine, ConnectionNotice, ConnectionBudget })
            AddResult(playback, () => (result.Text, result.Visibility));
        _refreshRowsV2.Add(() => connectionHeader.Visibility = ConnectionGroup.Visibility);

        AddHeaderV2(playback, SettingsTextV2.Video);
        Legacy(playback, SettingsTextV2.HardwareDecoding, HardwareDecodingButton, OnHardwareDecodingClick);
        Legacy(playback, SettingsTextV2.SdrBrightness, SdrBrightnessButton, OnSdrBrightnessClick);

        AddHeaderV2(playback, SettingsTextV2.Episodes);
        AddBooleanPicker(SettingsTextV2.AutoPlay, AutoPlayButton, () => _client?.Settings.AutoPlayNext ?? new BooleanSetting(true),
            (client, id) => _autoPlayBusy ? Task.CompletedTask : ChangeAutoPlayAsync(client, () => id == SettingsChoice.UseProfileId
                ? client.Settings.UseProfileSettingAsync() : client.Settings.SetAutoPlayNextAsync(id == "on")));
        Legacy(playback, SettingsTextV2.NextUp, NextUpButton, OnNextUpClick);
        Legacy(playback, SettingsTextV2.SkipIntros, IntroSkipButton, OnIntroSkipClick);
        AddBooleanPicker(SettingsTextV2.SkipCredits, SkipCreditsButton, () => _client?.Settings.AutoSkipCredits ?? new BooleanSetting(false),
            (client, id) => ChangeEpisodeSettingAsync(client, SettingsTextV2.SkipCredits, () => id == SettingsChoice.UseProfileId
                ? client.Settings.UseProfileAutoSkipCreditsAsync() : client.Settings.SetAutoSkipCreditsAsync(id == "on")));
        AddResult(playback, () => (PlaybackError.Text, PlaybackError.Visibility));

        Add(audio, SettingsTextV2.AudioLanguage, RowKindV2.Panel, select: ShowAudioLanguageV2,
            value: () => AppSettings.AudioLanguage is { } language ? SettingsLanguages.SubtitleLabel(language) : SettingsTextV2.ProfileSetting);

        Legacy(subtitles, SettingsTextV2.SubtitleMode, SubtitleModeButton, OnSubtitlePickerClick);
        Legacy(subtitles, SettingsTextV2.SubtitleLanguage, SubtitleLanguageButton, OnSubtitlePickerClick);
        Legacy(subtitles, SettingsTextV2.ForcedSubtitles, ForcedSubtitlesButton, OnForcedSubtitlesClick, RowKindV2.Toggle);
        AddHeaderV2(subtitles, SettingsTextV2.Look);
        var sample = CreateSampleV2(out var updateSample);
        _updateSampleV2 = updateSample;
        sample.Margin = new Thickness(0, 0, 0, Metrics.GapSmall);
        _panesV2[subtitles].Children.Add(sample);
        Legacy(subtitles, SettingsTextV2.XboxCaptions, MatchDeviceButton, OnMatchDeviceClick, RowKindV2.Toggle);
        Legacy(subtitles, SettingsTextV2.DeviceOnly, DeviceOnlyButton, OnDeviceOnlyClick, RowKindV2.Toggle, lockReason: CaptionLock);
        Legacy(subtitles, SettingsTextV2.FontSize, FontSizeButton, OnSubtitlePickerClick, lockReason: CaptionLock);
        Legacy(subtitles, SettingsTextV2.Font, FontFamilyButton, OnSubtitlePickerClick, lockReason: CaptionLock);
        Legacy(subtitles, SettingsTextV2.Colour, FontColorButton, OnSubtitlePickerClick, lockReason: CaptionLock);
        Legacy(subtitles, SettingsTextV2.Opacity, TextOpacityButton, OnSubtitlePickerClick, lockReason: CaptionLock,
            visible: () => TextOpacityButton.Visibility);
        Legacy(subtitles, SettingsTextV2.Outline, TextOutlineButton, OnTextOutlineClick, RowKindV2.Toggle, lockReason: CaptionLock);
        Legacy(subtitles, SettingsTextV2.OutlineColour, OutlineColorButton, OnSubtitlePickerClick, lockReason: CaptionLock);
        Legacy(subtitles, SettingsTextV2.BackgroundStyle, BackgroundStyleButton, OnSubtitlePickerClick, lockReason: CaptionLock);
        Legacy(subtitles, SettingsTextV2.BackgroundOpacity, BackgroundOpacityButton, OnSubtitlePickerClick, lockReason: CaptionLock);
        Legacy(subtitles, SettingsTextV2.BackgroundColour, BackgroundColorButton, OnSubtitlePickerClick, lockReason: CaptionLock);
        Legacy(subtitles, SettingsTextV2.Position, PositionButton, OnSubtitlePickerClick, lockReason: CaptionLock);
        Add(subtitles, SettingsTextV2.ResetLook, RowKindV2.Destructive, ResetAppearanceButton, () => OnResetAppearanceClick(ResetAppearanceButton, new()));
        AddResult(subtitles, () => (SubtitlesError.Text, SubtitlesError.Visibility));

        Add(appearance, SettingsTextV2.Accent, RowKindV2.Panel, select: ShowAccentV2, value: () =>
        {
            int index = SettingsAccent.SelectedSwatch(ProfileAccent.Override);
            return index == 0 ? SettingsTextV2.ServerAccent :
                index <= SettingsAccent.Presets.Count ? SettingsAccent.Presets[index - 1] : SettingsTextV2.Custom;
        });
        Legacy(appearance, SettingsTextV2.HomeSections, HomeSectionsButton, OnHomeSectionsClick);
        AddHeaderV2(appearance, SettingsTextV2.TopMenu);
        Legacy(appearance, SettingsTextV2.Audiobooks, ShowAudiobooksButton, OnShowAudiobooksClick, RowKindV2.Toggle);
        AddResult(appearance, () => (SettingsError.Text, SettingsError.Visibility));

        Add(about, SettingsTextV2.Version, RowKindV2.Info, value: () => AppVersion.Text);
        Add(about, SettingsTextV2.Privacy, RowKindV2.Panel, PrivacyPolicyButton, () => OnPrivacyPolicyClick(PrivacyPolicyButton, new()));
        Add(about, SettingsTextV2.Licences, RowKindV2.Panel, LicensesButton, () => OnLicensesClick(LicensesButton, new()));

        string? CaptionLock() => _client?.SubtitleSettings.MatchDevice == true ? SettingsTextV2.CaptionLock : null;
    }

    private RowV2 Add(CategoryV2 category, string title, RowKindV2 kind, Control? source = null, Action? select = null,
        Func<string>? value = null, Func<Visibility>? visible = null, Func<string?>? lockReason = null)
    {
        var row = AddRowV2(category, title, SettingsTextV2.Description(title), kind, select, lockReason);
        if (source is not null) _legacyRowsV2.Add(source, row);
        _refreshRowsV2.Add(() =>
        {
            row.Button.Visibility = visible?.Invoke() ?? Visibility.Visible;
            row.Value.Text = value?.Invoke() ?? string.Empty;
            PaintRowV2(row);
        });
        return row;
    }

    private void Legacy(CategoryV2 category, string title, SettingsValueRow source, Action<object, RoutedEventArgs> select,
        RowKindV2 kind = RowKindV2.Panel, Func<string>? value = null, Func<Visibility>? visible = null,
        Func<string?>? lockReason = null) =>
        Add(category, title, kind, source, () => select(source, new RoutedEventArgs()), value ?? (() => source.Value), visible, lockReason);

    private void AddResult(CategoryV2 category, Func<(string Text, Visibility Visibility)> result)
    {
        var text = TextV2(string.Empty, Metrics.Caption, LayoutColors.TextSecondary);
        text.Margin = new Thickness(Metrics.GapMedium, 0, 0, Metrics.GapSmall);
        text.TextWrapping = TextWrapping.Wrap;
        _panesV2[category].Children.Add(text);
        _refreshRowsV2.Add(() => (text.Text, text.Visibility) = result());
    }

    private void RefreshRowsV2()
    {
        if (!UsingSettingsV2) return;
        foreach (var refresh in _refreshRowsV2) refresh();
        if (_returnTarget is Button button && _rowsV2.ContainsKey(button) && button.Visibility == Visibility.Collapsed)
        {
            var target = VisibleRowsV2().FirstOrDefault() ?? _categoriesV2[_categoryV2].Button;
            FocusTarget(target);
        }
    }

    private void AddBooleanPicker(string title, Control source, Func<BooleanSetting> read, Func<Bale.Core.SiloClient, string, Task> save)
    {
        Add(CategoryV2.Playback, title, RowKindV2.Panel, source, () =>
        {
            if (_client is not { } client) return;
            var current = read();
            var id = current.DeviceOverride ? current.Value ? "on" : "off" : SettingsChoice.UseProfileId;
            SettingsChoice[] choices = [SettingsChoice.UseProfile, new("on", SettingsTextV2.On), new("off", SettingsTextV2.Off)];
            ShowChoicesV2(_legacyRowsV2[source].Button, new(title, choices, id),
                SettingsTextV2.ChoiceHint, async chosen => await save(client, chosen));
        }, () =>
        {
            var current = read();
            return current.DeviceOverride ? OnOff(current.Value) : SettingsTextV2.ProfileSetting + " · " + OnOff(current.Value);
        });
    }

    private void ShowAudioLanguageV2()
    {
        if (_returnTarget is not { } row) return;
        var current = AppSettings.AudioLanguage;
        SettingsChoice[] choices =
            [new(SettingsLanguages.Unset, SettingsTextV2.ProfileSetting), .. SettingsLanguages.SubtitleOptions(current, null).Skip(1)];
        ShowChoicesV2(row, new(SettingsTextV2.AudioLanguage, choices, current ?? SettingsLanguages.Unset),
            SettingsTextV2.ChoiceHint, id =>
            {
                try { AppSettings.AudioLanguage = id == SettingsLanguages.Unset ? null : id; }
                catch (Exception error) { Log.Error("Settings audio language", error); }
                RefreshRowsV2();
            });
    }

    private Border CreateSampleV2(out Action<SubtitleAppearance> update)
    {
        var sample = new Border
        {
            Height = Metrics.SettingsSubtitlePreviewHeight,
            CornerRadius = new CornerRadius(Metrics.ButtonRadius),
            Background = SubtitlePreview.Background,
            IsHitTestVisible = false,
        };
        var box = new Border { HorizontalAlignment = HorizontalAlignment.Center };
        var letters = new Grid();
        TextBlock[] outlines = [MakeOutline(-1, -1), MakeOutline(-1, 1), MakeOutline(1, -1), MakeOutline(1, 1)];
        var text = SampleText();
        foreach (var outline in outlines) letters.Children.Add(outline);
        letters.Children.Add(text);
        box.Child = letters;
        sample.Child = box;
        update = appearance => PaintSubtitlePreview(appearance, text, outlines, box);
        return sample;

        TextBlock SampleText() => new()
        {
            Text = SettingsTextV2.Sample,
            FontWeight = Windows.UI.Text.FontWeights.SemiBold,
        };

        TextBlock MakeOutline(double x, double y)
        {
            var outline = SampleText();
            outline.RenderTransform = new TranslateTransform { X = x, Y = y };
            return outline;
        }
    }
}
