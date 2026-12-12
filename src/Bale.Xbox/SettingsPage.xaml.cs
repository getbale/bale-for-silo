using Bale.Core;
using Bale.Core.Settings;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.System;
using Windows.UI.Core;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Controls.Primitives;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Media;
using Windows.UI.Xaml.Navigation;

namespace Bale.Xbox;

/// <summary>TvSettingsScreen.kt: focus-selected category rail, detail pane, then Back to Home.</summary>
public sealed partial class SettingsPage : Page, IBackHandler, IRestoresFocus
{
    private Control? _returnTarget;
    private Control? _subPageReturn;
    private SiloClient? _client;
    private string? _profileId;
    private CancellationTokenSource? _accountRead;
    private UIElement? _focusRoot;
    private bool _active;
    private bool _backPressed;
    private bool _signingOut;
    private Button? _linkReturn;
    private bool _autoPlayBusy;
    private CancellationTokenSource? _autoPlayRead;
    // Show Next Up / Skip Intros / Skip Credits (TvSettingsScreen.kt:1395, :1403, :1408): one write at a time, as for Auto-Play.
    private bool _episodeBusy;
    // Settings › Subtitles (TvSettingsScreen.kt TvSubtitleSettingsPane): one write at a time.
    private bool _subtitleBusy;
    private CancellationTokenSource? _subtitleRead;
    // The open picker tracks what a choice writes, a Subtitles sheet's picker, and the row Back or a choice returns to.
    private SettingsSheet? _sheet;
    private SubtitlePicker? _subtitlePicker;
    private Control? _sheetRow;
    // Settings → Playback → Streaming / Connection (TvSettingsScreen.kt, TvConnectionSettings.kt).
    private readonly DispatcherTimer _connectionClock = new() { Interval = TimeSpan.FromSeconds(1) };
    private bool _testing;
    private bool _resetBusy;
    private bool _resetFailed;
    private bool _modeBusy;
    private ConnectionSpeedNotice? _notice;

    public SettingsPage()
    {
        InitializeComponent();
        LearnedLimitButton.Value = ConnectionSettings.Reset;
        LearnedLimitError.Text = ConnectionSettings.ResetFailed;
        ConnectionSkipped.Text = ConnectionSettings.SkippedMetered;
        // A minute clock for the speed line's age and a second clock for a 429 countdown, in one.
        _connectionClock.Tick += (_, _) =>
        {
            if (OwnsSettings && _categoryV2 == CategoryV2.Playback) UpdateConnection();
        };
        Loaded += OnLoaded;
        Unloaded += (_, _) =>
        {
            DetachFocusBoundary();
#if DEBUG_SERVER
            CloseRust();
#endif
        };
        SignOutPrompt.SignOutRequested += OnSignOutRequested;
        SignOutPrompt.Dismissed += () => RestoreFocus();
        ResetPrompt.Confirmed += OnResetAppearanceConfirmed;
        ResetPrompt.Dismissed += () => FocusTarget(ResetAppearanceButton);
        LinkPrompt.Dismissing += () =>
        {
            var row = _linkReturn;
            _linkReturn = null;
            if (OwnsSettings && row is not null) FocusTarget(row);
        };
    }

    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        _active = true;
        _backPressed = _signingOut = false;
        _client = Session.Client;
        _profileId = _client?.ProfileId;
        SetLayoutV2();
        if (e.NavigationMode != NavigationMode.Back)
        {
            _subPageReturn = null;
            SelectCategoryV2(CategoryV2.Account);
        }
        else if (_subPageReturn is { } row)
        {
            ShowSubPageCategory(row);
            _returnTarget = row;
        }
#if DEBUG_SERVER
        TraceFocus($"navigated {e.NavigationMode}");
#endif
        PlaybackError.Visibility = Visibility.Collapsed;
        SubtitlesError.Visibility = Visibility.Collapsed;
        _notice = null;
        _resetFailed = _speedResetV2 = false;
        ConnectionSpeedService.Changed -= OnConnectionChanged;
        ConnectionSpeedService.Changed += OnConnectionChanged;
        _connectionClock.Start();
        UpdateAutoPlay();
        UpdateEpisodeSettings();
        UpdateSdrBrightness();
        UpdateHardwareDecoding();
        UpdateConnection();
        UpdateSubtitles();
        UpdateIdentity();
        UpdatePolicy();
        UpdateShowAudiobooks();
        var version = DeviceIdentity.Current().ClientVersion;
        AppVersion.Text = version;
        if (_client is { } client)
        {
            ServerName.Text = AppSettings.GetServerBranding(client.Server).ServerName ?? client.Server.Host;
            ServerAddress.Text = client.Server.GetLeftPart(UriPartial.Path);
            _ = ReadAccountAsync(client, _profileId);
            _ = ReadAutoPlayAsync(client, _profileId);
            _ = ReadSubtitlesAsync(client, _profileId);
            _ = ReadConnectionAsync(client, _profileId);
        }
        RefreshRowsV2();
    }

    protected override void OnNavigatedFrom(NavigationEventArgs e)
    {
        _active = false;
        _accountRead?.Cancel();
        _autoPlayRead?.Cancel();
        _subtitleRead?.Cancel();
        ConnectionSpeedService.Changed -= OnConnectionChanged;
        _connectionClock.Stop();
        DetachFocusBoundary();
        CloseCustomAccentV2(restore: false);
        CloseAccentV2(restore: false);
        PanelV2.Close(restore: false);
        _sheet = null;
        _subtitlePicker = null;
        ResetPrompt.Hide();
        _linkReturn = null;
        LinkPrompt.Hide();
        SignOutPrompt.Hide();
        base.OnNavigatedFrom(e);
    }

    private void OnLoaded(object sender, RoutedEventArgs e)
    {
        if (!_active) return;
        DetachFocusBoundary();
        _focusRoot = Window.Current.Content;
        if (_focusRoot is not null) _focusRoot.GettingFocus += OnGettingFocus;
#if DEBUG_SERVER
        SyncRust();
#endif
        RestoreFocus();
    }

    private void DetachFocusBoundary()
    {
        if (_focusRoot is not null) _focusRoot.GettingFocus -= OnGettingFocus;
        _focusRoot = null;
    }

    private bool OwnsSettings => _active && ReferenceEquals(Frame?.Content, this)
        && ReferenceEquals(_client, Session.Client) && _client?.ProfileId == _profileId;

    private async Task ReadAccountAsync(SiloClient client, string? profileId)
    {
        using var read = new CancellationTokenSource();
        _accountRead = read;
        try
        {
            await client.GetAccountAsync(read.Token);
            if (OwnsSettings && !read.IsCancellationRequested && client.ProfileId == profileId) UpdateIdentity();
        }
        catch (OperationCanceledException) when (read.IsCancellationRequested) { }
        catch (Exception error) { Log.Error("Settings account", error); }
        finally { if (ReferenceEquals(_accountRead, read)) _accountRead = null; }
    }

    private void UpdateIdentity()
    {
        var identity = SettingsAccount.From(_client?.Account, Session.ProfileName, AppSettings.AccountName);
        AccountName.Text = identity.Name;
        RefreshRowsV2();
    }

    private void FocusTarget(Control target)
    {
        if (_sourceRows.TryGetValue(target, out var v2)) target = v2.Button;
        if (target.Visibility == Visibility.Collapsed) target = _categoriesV2[_categoryV2].Button;
#if DEBUG_SERVER
        if (FocusRust(target)) return;
#endif
        _returnTarget = target;
        FocusRetry.Until(this, () => !OwnsSettings || (target.Focus(FocusState.Programmatic) && target.FocusState != FocusState.Unfocused));
    }

    public void RestoreFocus()
    {
        if (!OwnsSettings) return;
        // A sub-page's row lives in its own category's pane. Coming back, Windows first focuses the top category,
        // which shows Account's pane; show the row's category again before focusing it (Home sections is under
        // Appearance).
        // It stays pending until focus lands on the row (SubPageRowFocused): the first focus after a Back can come
        // from Windows or the shell before the page is loaded, and must not leave the viewer on Account.
#if DEBUG_SERVER
        // A Rust page another page closed meanwhile (one per thread) opens again before focus goes anywhere.
        if (_rust is { IsOpen: false }) SyncRust();
#endif
        if (_subPageReturn is { } row)
        {
            ShowSubPageCategory(row);
            _returnTarget = row;
        }
#if DEBUG_SERVER
        TraceFocus("restore");
#endif
        FocusTarget(_returnTarget ?? _categoriesV2[_categoryV2].Button);
    }

    private void ShowSubPageCategory(Control row)
    {
        var source = _sourceRows.TryGetValue(row, out var v2) ? v2.Button : row;
        foreach (var (category, pane) in _panesV2)
        {
            if (!pane.Children.Contains(source)) continue;
            if (category != _categoryV2) SelectCategoryV2(category);
            return;
        }
    }

    /// <summary>Focus reached a row: a pending sub-page return is done once it is that row.</summary>
    private void SubPageRowFocused(Control row)
    {
        if (_subPageReturn is { } pending
            && (ReferenceEquals(pending, row) || _sourceRows.TryGetValue(pending, out var v2) && ReferenceEquals(v2.Button, row)))
            _subPageReturn = null;
    }

    /// <summary>What the open sheet changes; a Subtitles sheet also names its <see cref="SubtitlePicker"/>.</summary>
    private enum SettingsSheet { ProfileLaunch, BufferingQuality, NextUp, IntroSkip, HardwareDecoding, SdrBrightness, Subtitles }

    /// <summary>
    /// Every picker row opens the one sheet (TvSettingsPickerSheet / TVSettingsPickerSheet, TVSettingsView.swift:370-378
    /// presentPicker) with its Bale.Core model: the checked row takes focus, else the first; Up/Down stop at its ends; Back
    /// or a choice closes it and focus returns to this row (<see cref="ClosePicker"/>).
    /// </summary>
    private void ShowPicker(SettingsSheet sheet, Control row, SettingsPickerModel model, SubtitlePicker? subtitle = null)
    {
        _returnTarget = _sheetRow = row;
        _sheet = sheet;
        _subtitlePicker = subtitle;
        if (_sourceRows.TryGetValue(row, out var v2))
        {
            FrameworkElement? sample = null;
            Action<string>? preview = null;
            Func<string, SubtitleAppearance>? look = null;
            if (subtitle is { } picker && picker is not (SubtitlePicker.Language or SubtitlePicker.Behavior)
                && _client?.SubtitleSettings is { } settings)
            {
                sample = CreateSampleV2(out var update);
                var current = settings.Appearance.Value;
                Func<string, SubtitleAppearance> apply = id => SubtitleSettingsPickers.Apply(picker, id, current) ?? current;
                look = apply;
                preview = id => update(apply(id));
            }
            ShowChoicesV2(v2.Button, model with { Title = v2.Label.Text }, OnPickerChosen, sample, preview, look);
        }
    }

    /// <summary>TVSettingsView.swift:380-416 dismissPicker / restorePickerFocus: the sheet closes, the row that opened it is focused.</summary>
    private void ClosePicker()
    {
        _sheet = null;
        _subtitlePicker = null;
        if (_sheetRow is { } row) FocusTarget(row);
    }

    /// <summary>
    /// A row of the open sheet was chosen: the sheet closes (focus back on its row), then the choice is written where its
    /// setting lives, this Xbox (Profile Selection, Hardware Decoding, SDR Brightness) or the server.
    /// </summary>
    private async void OnPickerChosen(string id)
    {
        if (!OwnsSettings || _sheet is not { } sheet) return;
        var subtitle = _subtitlePicker;
        var client = _client;
        ClosePicker();
        try
        {
            switch (sheet)
            {
                case SettingsSheet.ProfileLaunch: SaveProfileLaunch(id); break;
                case SettingsSheet.HardwareDecoding: SaveHardwareDecoding(id); break;
                case SettingsSheet.SdrBrightness: SaveSdrBrightness(id); break;
                case SettingsSheet.BufferingQuality when client is not null: await ChangeBufferingQualityAsync(client, id); break;
                case SettingsSheet.NextUp when client is not null: await ChangeNextUpAsync(client, id); break;
                case SettingsSheet.IntroSkip when client is not null: await ChangeIntroSkipAsync(client, id); break;
                case SettingsSheet.Subtitles when client is not null && subtitle is { } picker: await ChangeSubtitlePickerAsync(client, picker, id); break;
            }
        }
        catch (Exception error)
        {
            Log.Error("Settings picker choice", error);
        }
    }

    public bool OnBack()
    {
#if DEBUG_SERVER
        TraceFocus("back");
        if (CloseRustChoice()) return true;
        if (_rust?.AccentBack() == true) return true;
#endif
        if (SignOutPrompt.Dismiss()) return true;
        if (ResetPrompt.Dismiss()) return true;
        if (LinkPrompt.Dismiss()) return true;
        if (CloseCustomAccentV2() || CloseAccentV2()) return true;
        if (PanelV2.Close())
        {
            _sheet = null;
            _subtitlePicker = null;
            _sheetRow = null;
            return true;
        }
        return BackV2();
    }

    private void OnPreviewKeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (!OwnsSettings || SignOutPrompt.IsOpen || ResetPrompt.IsOpen || LinkPrompt.IsOpen) return;
        if (SettingsInput.IsBack(e.Key))
        {
            _backPressed = true;
            e.Handled = true;
            return;
        }
        var vertical = SettingsInput.VerticalStep(e.Key);
        var horizontal = SettingsInput.HorizontalStep(e.Key);
        if (PanelV2.IsOpen)
        {
            if (_customSwatchesV2.Length > 0 && (vertical != 0 || horizontal != 0)) MoveCustomAccentV2(horizontal, vertical);
            else if (vertical != 0) PanelV2.Move(vertical);
            e.Handled = vertical != 0 || horizontal != 0 || e.Key == VirtualKey.Tab;
            return;
        }
        if (_swatchesV2.Length > 0)
        {
            if (horizontal != 0)
            {
                int index = Math.Clamp(_swatchIndexV2 + horizontal, 0, _swatchesV2.Length - 1);
                FocusTarget(_swatchesV2[index]);
            }
            e.Handled = vertical != 0 || horizontal != 0 || e.Key == VirtualKey.Tab;
            return;
        }
        MoveFocusV2(e, vertical, horizontal);
    }

    private void OnPreviewKeyUp(object sender, KeyRoutedEventArgs e)
    {
        if (SignOutPrompt.IsOpen || ResetPrompt.IsOpen || LinkPrompt.IsOpen || !SettingsInput.IsBack(e.Key)) return;
        e.Handled = true;
        if (!_backPressed) return;
        _backPressed = false;
        OnBack();
    }

    private void OnGettingFocus(UIElement sender, GettingFocusEventArgs e)
    {
        try
        {
            // No focus leaves the open sheet: it goes back to the sheet's current option (TVSettingsPickerSheet's claimFocus).
            if (OwnsSettings) PanelV2.HoldFocus(e);
#if DEBUG_SERVER
            if (HoldRustFocus(e)) return;
#endif
            if (OwnsSettings && !PanelV2.IsOpen && _accentPanelV2 is { } palette &&
                !SettingsInput.IsWithin(e.NewFocusedElement, palette))
            {
                if (!e.TrySetNewFocusedElement(_swatchesV2[_swatchIndexV2])) e.Cancel = true;
            }
        }
        catch (Exception error) { Log.Error("Settings picker focus", error); }
    }

    private void OnAccountClick(object sender, RoutedEventArgs e)
    {
        if (!OwnsSettings) return;
        _returnTarget = AccountButton;
        Session.SwitchProfile(Frame);
    }

    private void OnHomeSectionsClick(object sender, RoutedEventArgs e)
    {
        if (!OwnsSettings) return;
        _returnTarget = HomeSectionsButton;
        _subPageReturn = HomeSectionsButton;
        Frame.Navigate(typeof(HomeSectionsPage));
    }

    private void UpdateShowAudiobooks() => ShowAudiobooksButton.Value = TopMenuSettings.ShowAudiobooks(_client) ? "On" : "Off";

    /// <summary>
    /// TvSettingsScreen.kt:1130 Show Audiobooks (TvSettingsViewModel.kt onShowAudiobooksTabChanged): stored on this Xbox for
    /// this server and profile; the top menu takes it on the way back to Home (TvMainShell.kt re-reads it per route).
    /// </summary>
    private void OnShowAudiobooksClick(object sender, RoutedEventArgs e)
    {
        if (!OwnsSettings || _client is not { } client || _profileId is not { } profileId) return;
        _returnTarget = ShowAudiobooksButton;
        if (TopMenuSettings.SetShowAudiobooks(client, profileId, !TopMenuSettings.ShowAudiobooks(client)))
        {
            SettingsError.Visibility = Visibility.Collapsed;
        }
        else
        {
            SettingsError.Text = "Bale couldn’t save the top menu preference on this Xbox. Try again.";
            SettingsError.Visibility = Visibility.Visible;
        }
        UpdateShowAudiobooks();
        RefreshRowsV2();
    }

    private void UpdatePolicy()
    {
        var automatic = AppSettings.OpenProfileAutomatically;
        ProfileSelectionButton.Value = ProfileLaunch.Label(automatic);
        RefreshRowsV2();
    }

    private void OnProfileSelectionClick(object sender, RoutedEventArgs e)
    {
        if (OwnsSettings) ShowPicker(SettingsSheet.ProfileLaunch, ProfileSelectionButton, ProfileLaunch.Picker(AppSettings.OpenProfileAutomatically));
    }

    /// <summary>ProfileLaunchPreferences.kt: only automatic/askEveryLaunch have an honored Bale policy, stored on this Xbox.</summary>
    private void SaveProfileLaunch(string id)
    {
        if (ProfileLaunch.FromId(id) is not { } automatic) return;
        try
        {
            AppSettings.OpenProfileAutomatically = automatic;
            AppSettings.ProfileRememberOfferAnswered = true;
            SettingsError.Visibility = Visibility.Collapsed;
        }
        catch (Exception error)
        {
            Log.Error("Save profile launch policy", error);
            SettingsError.Text = "Bale couldn’t save the profile preference on this Xbox. Try again.";
            SettingsError.Visibility = Visibility.Visible;
        }
        UpdatePolicy();
    }

    private async Task ReadAutoPlayAsync(SiloClient client, string? profileId)
    {
        _autoPlayRead?.Cancel();
        using var read = new CancellationTokenSource();
        _autoPlayRead = read;
        try
        {
            await client.Settings.RefreshAsync(read.Token);
            if (OwnsSettings && !read.IsCancellationRequested && client.ProfileId == profileId)
            {
                UpdateAutoPlay();
                UpdateEpisodeSettings();
                UpdateConnection();
            }
        }
        catch (OperationCanceledException) when (read.IsCancellationRequested) { }
        catch (Exception error) { Log.Error("Settings auto-play read", error); }
        finally { if (ReferenceEquals(_autoPlayRead, read)) _autoPlayRead = null; }
    }

    private void UpdateAutoPlay() => RefreshRowsV2();

    private void UpdateHardwareDecoding()
    {
        HardwareDecodingButton.Value = HardwareDecoding.Label(AppSettings.HardwareDecodingMode);
        RefreshRowsV2();
    }

    private void OnHardwareDecodingClick(object sender, RoutedEventArgs e)
    {
        if (OwnsSettings) ShowPicker(SettingsSheet.HardwareDecoding, HardwareDecodingButton, HardwareDecoding.Picker(AppSettings.HardwareDecodingMode));
    }

    private void SaveHardwareDecoding(string id)
    {
        try
        {
            AppSettings.HardwareDecodingMode = id;
            PlaybackError.Visibility = Visibility.Collapsed;
            PlaybackClaims.RefreshVersionMatch();
        }
        catch (Exception error)
        {
            Log.Error("Settings hardware decoding write", error);
            PlaybackError.Text = "Bale couldn’t save the hardware decoding preference on this Xbox. Try again.";
            PlaybackError.Visibility = Visibility.Visible;
        }
        UpdateHardwareDecoding();
    }

    private void UpdateSdrBrightness() => SdrBrightnessButton.Value = SdrBrightness.Label(AppSettings.SdrWhiteNits);

    /// <summary>The sheet checks this Xbox's stored white, Default while none (or an unknown value) is stored.</summary>
    private void OnSdrBrightnessClick(object sender, RoutedEventArgs e)
    {
        if (OwnsSettings) ShowPicker(SettingsSheet.SdrBrightness, SdrBrightnessButton, SdrBrightness.Picker(AppSettings.SdrWhiteNits));
    }

    /// <summary>A choice is stored on this Xbox only (no server value); the next playback attempt reads it.</summary>
    private void SaveSdrBrightness(string id)
    {
        try
        {
            AppSettings.SdrWhiteNits = SdrBrightness.FromId(id);
            PlaybackError.Visibility = Visibility.Collapsed;
        }
        catch (Exception error)
        {
            Log.Error("Settings SDR brightness write", error);
            PlaybackError.Text = "Bale couldn’t save the SDR brightness preference on this Xbox. Try again.";
            PlaybackError.Visibility = Visibility.Visible;
        }
        UpdateSdrBrightness();
        RefreshRowsV2();
    }

    private async Task ChangeAutoPlayAsync(SiloClient client, Func<Task<BooleanSetting>> change)
    {
        _autoPlayBusy = true;
        _autoPlayRead?.Cancel();
        var profileId = _profileId;
        try
        {
            await change();
            if (OwnsSettings && client.ProfileId == profileId) PlaybackError.Visibility = Visibility.Collapsed;
        }
        catch (Exception error)
        {
            Log.Error("Settings auto-play write", error);
            if (OwnsSettings)
            {
                PlaybackError.Text = "Bale couldn’t save Auto-Play on the server. Try again.";
                PlaybackError.Visibility = Visibility.Visible;
            }
        }
        finally
        {
            _autoPlayBusy = false;
            if (OwnsSettings && client.ProfileId == profileId)
            {
                UpdateAutoPlay();
                UpdateEpisodeSettings();
                UpdateConnection();
            }
        }
    }

    /// <summary>
    /// TvSettingsScreen.kt:1395/:1403/:1408: Show Next Up and Skip Intros show the effective value's label, Skip Credits
    /// On/Off, and Skip Credits' "Use Profile Setting" row only while this Xbox has its own value (focus moves up to the
    /// switch when it leaves).
    /// </summary>
    private void UpdateEpisodeSettings()
    {
        NextUpButton.Value = NextUpPromptChoices.Label(_client?.Settings.NextUpPromptSeconds.Value ?? NextUpPromptChoices.Default);
        IntroSkipButton.Value = IntroSkipModes.Label(_client?.Settings.IntroSkip.Value ?? IntroSkipModes.Default);
        RefreshRowsV2();
    }

    /// <summary>The sheet checks "Use profile setting" while this Xbox has no lead of its own (NextUpPromptChoices.SelectedId).</summary>
    private void OnNextUpClick(object sender, RoutedEventArgs e)
    {
        if (OwnsSettings) ShowPicker(SettingsSheet.NextUp, NextUpButton,
            NextUpPromptChoices.Picker(_client?.Settings.NextUpPromptSeconds ?? new IntegerSetting(NextUpPromptChoices.Default)));
    }

    /// <summary>A lead stores this Xbox's own value (profile_device); "Use profile setting" deletes it and rereads.</summary>
    private Task ChangeNextUpAsync(SiloClient client, string id) =>
        ChangeEpisodeSettingAsync(client, "Show Next Up", () => id == NextUpPromptChoices.UseProfileId
            ? client.Settings.UseProfileNextUpPromptSecondsAsync()
            : NextUpPromptChoices.FromId(id) is { } seconds ? client.Settings.SetNextUpPromptSecondsAsync(seconds) : Task.CompletedTask);

    /// <summary>The sheet checks "Use profile setting" while this Xbox has no value of its own (profileLayered).</summary>
    private void OnIntroSkipClick(object sender, RoutedEventArgs e)
    {
        if (OwnsSettings) ShowPicker(SettingsSheet.IntroSkip, IntroSkipButton, IntroSkipModes.Picker(_client?.Settings.IntroSkip ?? new IntroSkipSetting()));
    }

    /// <summary>A mode stores this Xbox's own value (profile_device); "Use profile setting" deletes it and rereads.</summary>
    private Task ChangeIntroSkipAsync(SiloClient client, string id) =>
        ChangeEpisodeSettingAsync(client, "Skip Intros", () => id == SettingsChoice.UseProfileId
            ? client.Settings.UseProfileIntroSkipModeAsync()
            : IntroSkipModes.FromWire(id) is { } mode ? client.Settings.SetIntroSkipModeAsync(mode) : Task.CompletedTask);

    private async Task ChangeEpisodeSettingAsync(SiloClient client, string name, Func<Task> change)
    {
        if (_episodeBusy) return;
        _episodeBusy = true;
        var profileId = _profileId;
        try
        {
            await change();
            if (OwnsSettings && client.ProfileId == profileId) PlaybackError.Visibility = Visibility.Collapsed;
        }
        catch (Exception error)
        {
            Log.Error("Settings " + name + " write", error);
            if (OwnsSettings && client.ProfileId == profileId)
            {
                PlaybackError.Text = "Bale couldn’t save " + name + " on the server. Try again.";
                PlaybackError.Visibility = Visibility.Visible;
            }
        }
        finally
        {
            _episodeBusy = false;
            if (OwnsSettings && client.ProfileId == profileId)
            {
                UpdateEpisodeSettings();
                UpdateAutoPlay();
                UpdateConnection();
            }
        }
    }

    /// <summary>Settings › Subtitles reads its values when Settings opens (one effective read for every row).</summary>
    private async Task ReadSubtitlesAsync(SiloClient client, string? profileId)
    {
        _subtitleRead?.Cancel();
        using var read = new CancellationTokenSource();
        _subtitleRead = read;
        try
        {
            await client.SubtitleSettings.RefreshAsync(read.Token);
            if (OwnsSettings && !read.IsCancellationRequested && client.ProfileId == profileId) UpdateSubtitles();
        }
        catch (OperationCanceledException) when (read.IsCancellationRequested) { }
        catch (Exception error) { Log.Error("Settings subtitles read", error); }
        finally { if (ReferenceEquals(_subtitleRead, read)) _subtitleRead = null; }
    }

    /// <summary>
    /// TvSubtitleSettingsPane: every row's value, Text Opacity only where the server's contract knows it (focus moves up
    /// when it leaves), the scope footer, and the preview in the effective appearance.
    /// </summary>
    private void UpdateSubtitles()
    {
        var settings = _client?.SubtitleSettings;
        var preferences = settings?.Preferences ?? new SubtitlePreferences();
        var setting = settings?.Appearance ?? new SubtitleAppearanceSetting(SubtitleAppearance.Default);
        var appearance = setting.Value;
        SubtitleLanguageButton.Value = SettingsLanguages.SubtitleLabel(preferences.Language);
        SubtitleModeButton.Value = SubtitleModes.Label(preferences.Mode);
        ForcedSubtitlesButton.Value = OnOff(preferences.ShowForced);
        MatchDeviceButton.Value = OnOff(settings?.MatchDevice == true);
        DeviceOnlyButton.Value = OnOff(setting.DeviceOverride);
        FontSizeButton.Value = SubtitleAppearanceOptions.FontSizeLabel(appearance.FontSize);
        FontFamilyButton.Value = SubtitleAppearanceOptions.FontFamilyLabel(appearance.FontFamily);
        FontColorButton.Value = SubtitleAppearanceOptions.FontColorLabel(appearance.FontColor);
        TextOpacityButton.Value = SubtitleAppearanceOptions.Percent(appearance.TextOpacity);
        TextOpacityButton.Visibility = Shown(setting.TextOpacitySupported);
        TextOutlineButton.Value = OnOff(appearance.TextOutline);
        OutlineColorButton.Value = SubtitleAppearanceOptions.OutlineColorLabel(appearance.TextOutlineColor);
        BackgroundStyleButton.Value = SubtitleAppearanceOptions.BackgroundStyleLabel(appearance.BackgroundStyle);
        BackgroundOpacityButton.Value = SubtitleAppearanceOptions.Percent(appearance.BackgroundOpacity);
        BackgroundColorButton.Value = SubtitleAppearanceOptions.BackgroundColorLabel(appearance.BackgroundColor);
        PositionButton.Value = SubtitleAppearanceOptions.PositionLabel(appearance.Position);
        // settings_subtitles_scopeDevice / settings_subtitles_scopeProfile.
        var effective = settings?.EffectiveAppearance(settings.MatchDevice ? SystemCaptions.Read() : null) ?? appearance;
        _sampleLookV2 = effective;
        _updateSampleV2?.Invoke(effective);
        RefreshRowsV2();
    }

    private static string OnOff(bool on) => on ? "On" : "Off";

    /// <summary>
    /// TvSettingsSubtitlePreview: the sample in the effective appearance's font (the faces the player draws with), size,
    /// colour and text opacity; a four-way 1px outline for Text Outline or the Outline style; the box only for Box; at the
    /// top, or 7 (18 for Lower Third) above the bottom.
    /// </summary>
    private static void PaintSubtitlePreview(SubtitleAppearance appearance, TextBlock sample,
        TextBlock[] outlines, Border sampleBox)
    {
        var safe = appearance.Sanitized();
        var family = new Windows.UI.Xaml.Media.FontFamily(SubtitleTextStyle.FontNameOf(safe.FontFamily));
        var size = SubtitleAppearanceOptions.PreviewFontSize(safe.FontSize);
        var outline = safe.TextOutline || safe.BackgroundStyle == SubtitleBackgroundStyle.Outline;
        var outlineBrush = PreviewBrush(safe.TextOutlineColor, 100);
        foreach (var text in outlines)
        {
            text.FontFamily = family;
            text.FontSize = size;
            text.Foreground = outlineBrush;
            text.Visibility = Shown(outline);
        }
        sample.FontFamily = family;
        sample.FontSize = size;
        sample.Foreground = PreviewBrush(safe.FontColor, safe.TextOpacity);
        var box = safe.BackgroundStyle == SubtitleBackgroundStyle.Box;
        sampleBox.Background = box ? PreviewBrush(safe.BackgroundColor, safe.BackgroundOpacity) : null;
        sampleBox.Padding = box ? new Thickness(7, 2, 7, 2) : new Thickness(0);
        sampleBox.VerticalAlignment = safe.Position == SubtitlePosition.Top ? VerticalAlignment.Top : VerticalAlignment.Bottom;
        sampleBox.Margin = new Thickness(0, 0, 0, safe.Position == SubtitlePosition.LowerThird ? 18 : 7);
    }

    /// <summary>A #rrggbb colour at a percentage opacity (a literal: code never reads XAML resources).</summary>
    private static SolidColorBrush PreviewBrush(string hex, int opacityPercent)
    {
        var (red, green, blue) = SubtitleAppearance.Rgb(hex);
        return new SolidColorBrush(Windows.UI.Color.FromArgb((byte)(Math.Clamp(opacityPercent, 0, 100) * 255 / 100), red, green, blue));
    }

    /// <summary>A picker row (its Tag names the SubtitlePicker): its sheet, the checked row focused (TvSettingsPickerSheet).</summary>
    private void OnSubtitlePickerClick(object sender, RoutedEventArgs e)
    {
        if (!OwnsSettings || _client is not { } client || sender is not Control row
            || !Enum.TryParse<SubtitlePicker>(row.Tag as string, out var picker)) return;
        var settings = client.SubtitleSettings;
        ShowPicker(SettingsSheet.Subtitles, row,
            SubtitleSettingsPickers.Build(picker, settings.Preferences, settings.LanguageSuggestions, settings.Appearance.Value), picker);
    }

    /// <summary>
    /// A chosen row: Language and Behavior write the profile's value (onSubtitleLanguageChanged / onSubtitleModeChanged);
    /// an appearance row saves the whole appearance, the profile's or this Xbox's own (editAppearance).
    /// </summary>
    private async Task ChangeSubtitlePickerAsync(SiloClient client, SubtitlePicker picker, string id)
    {
        var settings = client.SubtitleSettings;
        if (picker == SubtitlePicker.Language)
            await ChangeSubtitleSettingAsync(client, "the subtitle language", () => settings.SetLanguageAsync(id));
        else if (picker == SubtitlePicker.Behavior)
        {
            if (SubtitleModes.FromWire(id) is { } mode) await ChangeSubtitleSettingAsync(client, "the subtitle behavior", () => settings.SetModeAsync(mode));
        }
        else if (SubtitleSettingsPickers.Apply(picker, id, settings.Appearance.Value) is { } next)
            await ChangeSubtitleSettingAsync(client, "the subtitle appearance", () => settings.SetAppearanceAsync(next));
    }

    /// <summary>TvSettingsScreen.kt SettingsToggleRow: Show Forced Subtitles is the profile's (onShowForcedSubtitlesChanged).</summary>
    private async void OnForcedSubtitlesClick(object sender, RoutedEventArgs e)
    {
        if (!OwnsSettings || _client is not { } client) return;
        _returnTarget = ForcedSubtitlesButton;
        var settings = client.SubtitleSettings;
        await ChangeSubtitleSettingAsync(client, "Show Forced Subtitles", () => settings.SetShowForcedAsync(!settings.Preferences.ShowForced));
    }

    /// <summary>Use Device Settings: this Xbox only (setSubtitleMatchesDevice is a local write), for this server and profile.</summary>
    private void OnMatchDeviceClick(object sender, RoutedEventArgs e)
    {
        if (!OwnsSettings || _client is not { } client) return;
        _returnTarget = MatchDeviceButton;
        var settings = client.SubtitleSettings;
        if (settings.SetMatchDevice(!settings.MatchDevice)) SubtitlesError.Visibility = Visibility.Collapsed;
        else
        {
            SubtitlesError.Text = "Bale couldn’t save Use Device Settings on this Xbox. Try again.";
            SubtitlesError.Visibility = Visibility.Visible;
        }
        UpdateSubtitles();
    }

    /// <summary>Only on This Device: on keeps a copy for this Xbox; off deletes it and goes back to the profile's.</summary>
    private async void OnDeviceOnlyClick(object sender, RoutedEventArgs e)
    {
        if (!OwnsSettings || _client is not { } client) return;
        _returnTarget = DeviceOnlyButton;
        var settings = client.SubtitleSettings;
        await ChangeSubtitleSettingAsync(client, "Only on This Device",
            () => settings.SetAppearanceOnlyOnThisDeviceAsync(!settings.Appearance.DeviceOverride));
    }

    private async void OnTextOutlineClick(object sender, RoutedEventArgs e)
    {
        if (!OwnsSettings || _client is not { } client) return;
        _returnTarget = TextOutlineButton;
        var settings = client.SubtitleSettings;
        var appearance = settings.Appearance.Value;
        await ChangeSubtitleSettingAsync(client, "the subtitle appearance",
            () => settings.SetAppearanceAsync(appearance with { TextOutline = !appearance.TextOutline }));
    }

    /// <summary>TvSettingsConfirmDialog: settings_subtitles_resetTitle / _resetMessage / _resetConfirm.</summary>
    private void OnResetAppearanceClick(object sender, RoutedEventArgs e)
    {
        if (!OwnsSettings) return;
        _returnTarget = ResetAppearanceButton;
        ResetPrompt.Show("Reset subtitle appearance?", "This restores every subtitle appearance option to its default.", "Reset");
    }

    /// <summary>resetSubtitleAppearance: the contract default, saved where edits go (the profile's, or this Xbox's own).</summary>
    private async void OnResetAppearanceConfirmed()
    {
        if (!OwnsSettings || _client is not { } client) return;
        FocusTarget(ResetAppearanceButton);
        await ChangeSubtitleSettingAsync(client, "the subtitle appearance", () => client.SubtitleSettings.SetAppearanceAsync(SubtitleAppearance.Default));
    }

    private async Task ChangeSubtitleSettingAsync(SiloClient client, string name, Func<Task> change)
    {
        if (_subtitleBusy) return;
        _subtitleBusy = true;
        // A read that started before this write must not land after it with the old value.
        _subtitleRead?.Cancel();
        var profileId = _profileId;
        try
        {
            await change();
            if (OwnsSettings && client.ProfileId == profileId) SubtitlesError.Visibility = Visibility.Collapsed;
        }
        catch (Exception error)
        {
            Log.Error("Settings subtitles write", error);
            if (OwnsSettings && client.ProfileId == profileId)
            {
                SubtitlesError.Text = "Bale couldn’t save " + name + " on the server. Try again.";
                SubtitlesError.Visibility = Visibility.Visible;
            }
        }
        finally
        {
            _subtitleBusy = false;
            if (OwnsSettings && client.ProfileId == profileId) UpdateSubtitles();
        }
    }

    /// <summary>
    /// Settings reads the connection when Playback settings opens, after a network change while it is open (via
    /// <see cref="ConnectionSpeedService.Changed"/>), and after Reset and Test speed (buffering-quality design,
    /// "Settings").
    /// </summary>
    private async Task ReadConnectionAsync(SiloClient client, string? profileId)
    {
        try { await ConnectionSpeedService.ReadAsync(client); }
        catch (Exception error) { Log.Error("Settings connection read", error); }
        if (OwnsSettings && client.ProfileId == profileId) UpdateConnection();
    }

    private void OnConnectionChanged() =>
        _ = Dispatcher.RunAsync(CoreDispatcherPriority.Normal, () =>
        {
            if (OwnsSettings) UpdateConnection();
        });

    private void UpdateConnection()
    {
        var speed = _client?.Playback.Speed;
        var view = ConnectionSettings.Build(_client?.Settings.BufferingQuality ?? new BufferingQualitySetting(), speed?.Connection,
            speed?.Schedule is not null, speed?.Metered == true, _testing, _notice, DateTimeOffset.UtcNow, TimeZoneInfo.Local);
        BufferingQualityButton.Visibility = Shown(view.ModeShown);
        BufferingQualityButton.Value = view.ModeValue;
        LearnedLimitButton.Visibility = Shown(view.LearnedLimit is not null);
        LearnedLimitButton.Label = view.LearnedLimit ?? string.Empty;
        LearnedLimitError.Visibility = Shown(_resetFailed && view.LearnedLimit is not null);
        ConnectionGroup.Visibility = Shown(view.ConnectionShown);
        ConnectionSpeedButton.Visibility = Shown(view.ConnectionShown && !view.Skipped);
        ConnectionSpeedInfoRow.Visibility = ConnectionSkipped.Visibility = Shown(view.Skipped);
        ConnectionSpeedButton.Value = view.TestValue;
        SetLine(ConnectionSpeedLine, view.SpeedLine);
        SetLine(ConnectionNotice, view.Notice);
        SetLine(ConnectionBudget, view.Budget);
        RefreshRowsV2();
    }

    private static Visibility Shown(bool shown) => shown ? Visibility.Visible : Visibility.Collapsed;

    private static void SetLine(TextBlock line, string? text)
    {
        if (line.Text != (text ?? string.Empty)) line.Text = text ?? string.Empty;
        line.Visibility = Shown(text is not null);
    }

    /// <summary>Where focus goes when the learned-limit row leaves: the mode row, else the next row down.</summary>
    private Control ResetFocusTarget =>
        new Control[] { BufferingQualityButton, ConnectionSpeedButton }.FirstOrDefault(row => row.Visibility == Visibility.Visible) ?? AutoPlayButton;

    /// <summary>Test speed: the accurate test (up to 10 s). The row stays focusable while it runs; a second press is ignored.</summary>
    private async void OnTestSpeedClick(object sender, RoutedEventArgs e)
    {
        if (!OwnsSettings || _testing || _client is not { } client) return;
        _returnTarget = ConnectionSpeedButton;
        var profileId = _profileId;
        _testing = true;
        _notice = null;
        UpdateConnection();
        ConnectionSpeedNotice? notice;
        try { notice = await ConnectionSpeedService.TestSpeedAsync(); }
        catch (Exception error)
        {
            Log.Error("Settings test speed", error);
            notice = new ConnectionSpeedNotice(ConnectionSpeedNoticeKind.Failed);
        }
        _testing = false;
        if (!OwnsSettings || client.ProfileId != profileId) return;
        _notice = notice;
        UpdateConnection();
    }

    /// <summary>Reset: DELETE the learned limit, then read the connection again. Focus moves up first.</summary>
    private async void OnLearnedLimitResetClick(object sender, RoutedEventArgs e)
    {
        if (!OwnsSettings || _resetBusy || _client is not { } client) return;
        _resetBusy = true;
        var profileId = _profileId;
        FocusTarget(ResetFocusTarget);
        bool reset;
        try { reset = await client.Playback.ResetLearnedLimitAsync(CancellationToken.None); }
        catch (Exception error)
        {
            Log.Error("Settings learned-limit reset", error);
            reset = false;
        }
        if (OwnsSettings && client.ProfileId == profileId)
        {
            _resetFailed = !reset;
            _speedResetV2 = reset;
            UpdateConnection();
        }
        if (reset) await ReadConnectionAsync(client, profileId);
        _resetBusy = false;
    }

    /// <summary>The sheet checks "Use profile setting" while this Xbox has no value of its own.</summary>
    private void OnBufferingQualityClick(object sender, RoutedEventArgs e)
    {
        if (OwnsSettings) ShowPicker(SettingsSheet.BufferingQuality, BufferingQualityButton,
            BufferingQualityModes.Picker(_client?.Settings.BufferingQuality ?? new BufferingQualitySetting()));
    }

    /// <summary>A mode stores this Xbox's own value (profile_device); "Use profile setting" deletes it.</summary>
    private async Task ChangeBufferingQualityAsync(SiloClient client, string id)
    {
        if (_modeBusy) return;
        _modeBusy = true;
        var profileId = _profileId;
        try
        {
            if (id == SettingsChoice.UseProfileId) await client.Settings.UseProfileBufferingQualityModeAsync();
            else if (BufferingQualityModes.FromWire(id) is { } mode) await client.Settings.SetBufferingQualityModeAsync(mode);
            if (OwnsSettings && client.ProfileId == profileId) PlaybackError.Visibility = Visibility.Collapsed;
        }
        catch (Exception error)
        {
            Log.Error("Settings buffering quality write", error);
            if (OwnsSettings && client.ProfileId == profileId)
            {
                PlaybackError.Text = "Bale couldn’t save Lower quality when buffering on the server. Try again.";
                PlaybackError.Visibility = Visibility.Visible;
            }
        }
        finally
        {
            _modeBusy = false;
            if (OwnsSettings && client.ProfileId == profileId) UpdateConnection();
        }
    }

    private void OnSignOutClick(object sender, RoutedEventArgs e)
    {
        if (!OwnsSettings || _signingOut) return;
        _returnTarget = SignOutButton;
        SignOutPrompt.Show();
    }

    private void OnAccountsClick(object sender, RoutedEventArgs e)
    {
        if (!OwnsSettings || _signingOut) return;
        _returnTarget = AccountsButton;
        Frame.Navigate(typeof(ServerListPage));
    }

    private void OnPrivacyPolicyClick(object sender, RoutedEventArgs e) => ShowLink(PrivacyPolicyButton, "Privacy Policy",
        // TvPrivacyPolicyDialog's copy (strings.xml diagnostics_privacyPolicy_scan).
        "Scan this code with your phone, or type the address below, to read the full policy.",
        AboutLinks.PrivacyPolicyUrl, "Scan to read the privacy policy on your phone");

    private void OnLicensesClick(object sender, RoutedEventArgs e) => ShowLink(LicensesButton, "Licenses",
        "Bale is free software under the GNU AGPL, version 3 or later, and includes open-source components under their own "
        + "licenses. Scan this code, or type the address below, for the source code, the licenses and the notices.",
        AboutLinks.SourceUrl, "Scan to open Bale's source code and licenses on your phone");

    private void ShowLink(Button row, string title, string message, string url, string qrName)
    {
        if (!OwnsSettings || _signingOut || LinkPrompt.IsOpen) return;
        _returnTarget = _linkReturn = row;
        LinkPrompt.Show(title, message, url, qrName);
    }

    private async void OnSignOutRequested(bool removeServer)
    {
        if (!OwnsSettings || _signingOut) return;
        _signingOut = true;
        await Session.SignOutAsync(removeServer);
        if (_active && ReferenceEquals(Frame.Content, this) && Session.Client is null)
        {
            if (MainPage.TryOpenSaved(Frame)) return;
            Frame.Navigate(typeof(MainPage));
            Frame.BackStack.Clear();
        }
    }
}
