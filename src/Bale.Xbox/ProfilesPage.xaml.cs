using Bale.Core.Auth;
using Bale.Core.Profiles;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Microsoft.Kiota.Abstractions;
using Windows.System;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Navigation;

namespace Bale.Xbox;

/// <summary>Who's watching, including the remote-first PIN and first-pick remember offer.</summary>
public sealed partial class ProfilesPage : Page, IBackHandler, IRestoresFocus, ILeaveHost
{
    private CancellationTokenSource? _loading;
    private CancellationTokenSource? _pinVerification;
    private ProfileView? _pinProfile;
    private ProfileView? _chosen;
    private int _lastProfileIndex;
    // The tile that opened the editor (a profile id, empty for Add), and whether Add started the manage mode.
    private string? _returnTo;
    private bool _addEndsManaging;
    private bool _active;
    private bool _verifying;
    private bool _leaving;

    private RustSurface? _rustError;

#if DEBUG_SERVER
    internal string DebugRustError => RustSurface.DebugLine("error", _rustError, FullScreenErrorText.Text);
#endif

    public ProfilesPage()
    {
        InitializeComponent();
        LayoutV2.CentreError(FullScreenErrorPanel, FullScreenErrorText, RetryButton);
        BuildLayout();
        AccentGradient.Attach(Root);
        NavigationCacheMode = NavigationCacheMode.Required;
        _reverify = new(PinPrompt, ViewFor);
        RetryButton.PreviewKeyDown += OnRetryPreviewKeyDown;
        PinPrompt.PinEntered += pin => _ = VerifyPinAsync(pin);
        PinPrompt.Dismissed += () => { if (_pinProfile is not null) ClosePin(); };
        SignOutPrompt.SignOutRequested += OnSignOutRequested;
        SignOutPrompt.Dismissed += RestoreSignOutFocus;
        RememberPrompt.SecondaryClicked += () => AnswerRememberOffer(remember: true);
        RememberPrompt.Dismissed += () => AnswerRememberOffer(remember: false);
    }

    protected override async void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        _active = true;
        _leaving = false;
        var household = e.Parameter as ProfileNavigation;
        if (household is null && Session.Client is { } client) household = new(client.Profiles, client.Browse.Resolve);
        if (household is null) return;
        var returning = e.NavigationMode == NavigationMode.Back && ReferenceEquals(_household?.Repository, household.Repository);
        _pinProfile = _chosen = null;
        _pinForManagement = _verifying = false;
        _pinVerification = null;
        RememberPrompt.Hide();
        // Back from an editor opened by Add in the picker's own mode: the picker comes back in that mode.
        if (returning && _addEndsManaging) _gate?.Done();
        _addEndsManaging = false;
        if (!returning)
        {
            _returnTo = null;
            _lastProfileIndex = 0;
            _focusInUtilities = false;
            _lastAction = null;
        }
        if (!ReferenceEquals(_household?.Repository, household.Repository))
        {
            _profiles = [];
            ClearTiles();
            _gate = new(household.Repository.Management);
            _lastProfileIndex = 0;
            _focusInUtilities = false;
            _lastAction = null;
        }
        _household = household;
        _reverify.Activate(household.Repository.Management);
        await LoadAsync(restoreFocus: returning);
        // The profile menu's Add Profile: the picker's Add, primary PIN first (ProfileMenuRow.kt).
        if (household.StartAdd && e.NavigationMode != NavigationMode.Back && CanUsePicker && _gate is not null && _profiles.Count > 0
            && CanAddProfile)
            RequestAdd();
#if DEBUG_SERVER
        if (household is { IsPreview: true, StartPin: true } && e.NavigationMode != NavigationMode.Back && CanUsePicker
            && _profiles.FirstOrDefault(profile => profile.HasPin == true) is { } locked)
        {
            _gate?.Done();
            RebuildProfiles(restoreFocus: false);
            OpenPin(ViewFor(locked));
        }
#endif
    }

    protected override void OnNavigatedFrom(NavigationEventArgs e)
    {
        base.OnNavigatedFrom(e);
        _rustError?.Dispose();
        _active = false;
        CloseRust();
        _loading?.Cancel();
        _pinVerification?.Cancel();
        _reverify.Deactivate();
        if (e.SourcePageType != typeof(ProfileEditorPage)) _gate?.Done();
        if (!IsProfilePreview && e.SourcePageType != typeof(ProfileEditorPage) && e.SourcePageType != typeof(ChangeAccountPage))
            Session.ForgetProfileSwitchReturn();
        PinPrompt.Hide(restoreFocus: false);
        SignOutPrompt.Hide();
        RememberPrompt.Hide();
        LeavePromptHost.Hide();
    }

    public LeaveDialog LeavePrompt => LeavePromptHost;

    public bool OnBack()
    {
        if (LeavePromptHost.IsOpen) return true;
        if (RememberPrompt.Dismiss() || _reverify.Dismiss() || SignOutPrompt.Dismiss()) return true;
        if (_pinProfile is not null)
        {
            ClosePin();
        }
        else if (CanUsePicker && PickerPanel.Visibility == Visibility.Visible && _gate?.IsManaging == true)
        {
            FinishManaging(); // Back does the same as Done.
        }
        else
        {
#if DEBUG_SERVER
            if (IsProfilePreview) return DebugServer.CloseAuthPreview(Frame);
#endif
            // ProfileSelectionView.swift: Back dismisses the switch only after its child prompts have had a turn.
            if (_leaving || Session.TryCancelProfileSwitch(Frame)) return true;
            LeavePromptHost.Show();
        }
        return true;
    }

    private async void OnRetryClick(object sender, RoutedEventArgs e)
    {
        if (CanUsePicker) await LoadAsync();
    }

    private async Task LoadAsync(bool restoreFocus = false)
    {
        if (_household is not { } household || !IsCurrent) return;
        var client = household.IsPreview ? null : Session.Client;
        _loading?.Cancel();
        using var loading = new CancellationTokenSource();
        _loading = loading;
        SetLoadState(isLoading: true);
        SetAccountName(household.IsPreview ? "Preview household" : client?.Account?.Username ?? AppSettings.AccountName);
        try
        {
#if DEBUG_SERVER
            if (!household.IsPreview) DebugServer.ThrowIfProfilesFaulted();
#endif
            var profiles = await household.Repository.ListAsync(loading.Token);
            if (!IsCurrent || loading.IsCancellationRequested || !ReferenceEquals(_household, household)) return;
            _profiles = profiles;
            if (client is not null) Session.RecordProfileCount(client, profiles.Count);
            RebuildProfiles(restoreFocus);
            SetLoadState(isLoading: false);
            RestoreFocus();
            if (client is { Account: null })
            {
                try
                {
                    var account = await client.GetAccountAsync(loading.Token);
                    if (IsCurrent && !loading.IsCancellationRequested && ReferenceEquals(Session.Client, client))
                    {
                        SetAccountName(account?.Username);
                        AppSettings.AccountName = account?.Username;
                    }
                }
                catch (Exception ex) when (ex is not ApiException { ResponseStatusCode: 401 } && ex is not OperationCanceledException)
                {
                    // TvProfileSelectionScreen.kt reserves the account line while the account loads.
                    // A missing account label must not hide already-loaded profiles when offline.
                    Log.Error("Profile account name", ex);
                }
            }
        }
        catch (OperationCanceledException) when (loading.IsCancellationRequested)
        {
        }
        catch (Exception ex)
        {
            Log.Error("Profiles load", ex);
            if (IsCurrent && !loading.IsCancellationRequested && ReferenceEquals(_household, household))
            {
                // TvProfileSelectionViewModel.kt: network failures use this copy; API errors keep their message.
                // A temporary password says where to change it (65664d7ce).
                ShowError(ex is HttpRequestException ? "Network error. Please try again."
                    : ProfileRepository.IsPasswordChangeRequired(ex) ? ProfileRepository.PasswordChangeRequiredMessage
                    : string.IsNullOrWhiteSpace(ex.Message) ? "Failed to load profiles" : ex.Message);
            }
        }
        finally
        {
            if (ReferenceEquals(_loading, loading))
            {
                _loading = null;
                StartScreen.Visibility = Visibility.Collapsed;
            }
        }
    }

    private void SetAccountName(string? name)
    {
        _accountName = name;
        ShowHeading(_gate?.IsManaging == true);
    }

    private void SetLoadState(bool isLoading, string? error = null)
    {
        var state = new ProfilePickerState(isLoading, _tiles.Count, error);
        PickerPanel.Visibility = state.ShowPicker ? Visibility.Visible : Visibility.Collapsed;
        StartScreen.Visibility = state.ShowLoading ? Visibility.Visible : Visibility.Collapsed;
        FullScreenErrorText.Text = _inlineError.Text = error ?? string.Empty;
        if (!state.ShowFullScreenError)
        {
            if (_rustError?.Drawing == true && RetryButton.FocusState != FocusState.Unfocused)
                BackBar.FocusFor(this);
            _rustError?.Dispose();
        }
        FullScreenErrorPanel.Visibility = state.ShowFullScreenError ? Visibility.Visible : Visibility.Collapsed;
        if (state.ShowFullScreenError && RustProfilesSwitch.Enabled)
            (_rustError ??= new RustSurface(FullScreenErrorPanel, error: (FullScreenErrorText, RetryButton))).Show();
        _inlineError.Visibility = state.ShowInlineError ? Visibility.Visible : Visibility.Collapsed;
        SyncRust();
    }

    private void ShowError(string error)
    {
        SetLoadState(isLoading: false, error);
        if (FullScreenErrorPanel.Visibility == Visibility.Visible)
        {
            // StatusViews.kt: Retry is the only focusable control on the full-screen error.
            FocusRetry.Until(FullScreenErrorPanel, () => !_active || FullScreenErrorPanel.Visibility != Visibility.Visible || RetryButton.Focus(FocusState.Programmatic));
        }
    }

    private void OnRetryPreviewKeyDown(object sender, KeyRoutedEventArgs e)
    {
        var (x, y) = Direction(e.Key);
        if (x != 0 || y != 0)
        {
            // StatusViews.kt has no picker actions behind Retry, so every directional edge stays put.
            e.Handled = true;
        }
    }

    private void OnProfileClick(ProfileView chosen)
    {
        if (!CanUsePicker) return;
        if (chosen.IsAdd) { RequestAdd(); return; }
        if (string.IsNullOrEmpty(chosen.Profile.Id)) return;
        if (_gate?.IsManaging == true) { OpenEditor(chosen.Profile); return; }
        if (chosen.Profile.HasPin == true) OpenPin(chosen);
        else
        {
            if (!IsProfilePreview) Session.Client!.UseProfile(chosen.Profile.Id);
            CompleteSelection(chosen);
        }
    }

    private void OpenPin(ProfileView chosen, bool management = false)
    {
        _pinProfile = chosen;
        _pinForManagement = management;
        _verifying = false;
        PinPrompt.Show(chosen, management ? "Enter this PIN to manage profiles" : "Enter your PIN");
    }

    private void ClosePin()
    {
        _pinVerification?.Cancel();
        if (!_pinForManagement && !IsProfilePreview && Session.Client is { ProfileId: not null } client)
            client.UseProfile(null);
        _gate?.CancelPin();
        ReturnFocusToProfile(_pinProfile?.Profile.Id);
        _pinForManagement = false;
        _pinProfile = null;
        _verifying = false;
        PinPrompt.Hide(restoreFocus: false);
        RestoreFocus();
    }

    private async Task VerifyPinAsync(string pin)
    {
        if (_pinProfile is not { } chosen || _household is not { } household || !IsCurrent || _verifying)
        {
            return;
        }

        using var verification = new CancellationTokenSource();
        _pinVerification = verification;
        _verifying = true;
        PinPrompt.SetVerifying(true);
        try
        {
            var management = _pinForManagement;
            var proof = management || household.IsPreview ? await household.Repository.VerifyPinAsync(chosen.Profile.Id!, pin, verification.Token) : null;
            var valid = management || household.IsPreview ? !string.IsNullOrWhiteSpace(proof)
                : await Session.Client!.VerifyPinAsync(chosen.Profile.Id!, pin, verification.Token);
            if (!IsCurrent || verification.IsCancellationRequested || !ReferenceEquals(_pinProfile, chosen) || !ReferenceEquals(_household, household))
            {
                return;
            }

            if (valid)
            {
                _pinProfile = null;
                _pinForManagement = false;
                PinPrompt.Hide(restoreFocus: false);
                if (management)
                {
                    ReturnFocusToProfile(chosen.Profile.Id);
                    ApplyManagementAction(_gate!.CompletePin(proof));
                }
                else CompleteSelection(chosen);
            }
            else
            {
                PinPrompt.ShowError("Wrong PIN. Try again.");
            }
        }
        catch (OperationCanceledException) when (verification.IsCancellationRequested)
        {
        }
        catch (Exception ex)
        {
            Log.Error("Profile PIN", ex);
            if (IsCurrent && !verification.IsCancellationRequested && ReferenceEquals(_pinProfile, chosen))
            {
                PinPrompt.ShowError("Network error. Please try again.");
            }
        }
        finally
        {
            if (ReferenceEquals(_pinVerification, verification))
            {
                _pinVerification = null;
                _verifying = false;
            }
        }
    }

    private void CompleteSelection(ProfileView chosen)
    {
        if (IsProfilePreview)
        {
            ShowError($"Preview selected {chosen.Name}; signed-in profile unchanged.");
            RestoreFocus();
            return;
        }
        _chosen = chosen;
        Session.ProfileName = chosen.Name;
        Session.ProfileAvatar = chosen.AvatarUrl;
        if (!AppSettings.ProfileRememberOfferAnswered)
        {
            // Offered on the first pick, once; dismissal means keep asking.
            RememberPrompt.ShowModal(
                title: $"Open {chosen.Name} automatically?",
                message: "Bale can skip Who's watching and open this profile when it starts on this TV. You can change this later in Settings.",
                primaryLabel: "Ask every time",
                secondaryLabel: "Remember",
                initialFocus: SkylineModalDialogAction.Secondary);
            return;
        }

        OpenHome();
    }

    private void AnswerRememberOffer(bool remember)
    {
        if (_chosen is null || _leaving)
        {
            return;
        }
        AppSettings.OpenProfileAutomatically = remember;
        AppSettings.ProfileRememberOfferAnswered = true;
        OpenHome();
    }

    private void OpenHome()
    {
        if (IsProfilePreview) return;
        _leaving = true;
        Session.ForgetProfileSwitchReturn();
        Session.Persist();
        Frame.Navigate(typeof(ShellPage));
        Frame.BackStack.Clear();
    }

    private void OnSignOutClick(object sender, RoutedEventArgs e)
    {
        if (IsProfilePreview) { ShowError("Profile preview; signed-in session unchanged."); return; }
        if (CanUsePicker) SignOutPrompt.Show();
    }

    private async void OnSignOutRequested(bool removeServer) => await LeaveServerAsync(removeServer);

    private void RestoreSignOutFocus()
    {
        // TvProfileSelectionScreen.kt keeps the utility row mounted behind the dialog.
        if (RustOpen)
        {
            _focusInUtilities = true;
            _lastAction = SignOutButton;
            RestoreFocus();
            return;
        }
        FocusRetry.Until(SignOutButton, () => !_active || _leaving || SignOutPrompt.IsOpen
            || PickerPanel.Visibility != Visibility.Visible || SignOutButton.Focus(FocusState.Programmatic));
    }

    private void OnChangeAccountClick(object sender, RoutedEventArgs e)
    {
        if (IsProfilePreview) { ShowError("Profile preview; signed-in server unchanged."); return; }
        if (CanUsePicker) Frame.Navigate(typeof(ChangeAccountPage));
    }

    private async Task LeaveServerAsync(bool removeServer = false)
    {
        if (_leaving || IsProfilePreview)
        {
            return;
        }
        _leaving = true;
        _loading?.Cancel();
        await Session.SignOutAsync(removeServer);
        if (_active && Session.Client is null)
        {
            // TvAppNavigation.kt: keep → Login, remove → resolve remaining server or ServerSetup.
            if (MainPage.TryOpenSaved(Frame)) return;
            Frame.Navigate(typeof(MainPage));
            Frame.BackStack.Clear();
        }
    }

    private static (int X, int Y) Direction(VirtualKey key) => key switch
    {
        VirtualKey.Left or VirtualKey.GamepadDPadLeft or VirtualKey.GamepadLeftThumbstickLeft => (-1, 0),
        VirtualKey.Right or VirtualKey.GamepadDPadRight or VirtualKey.GamepadLeftThumbstickRight => (1, 0),
        VirtualKey.Up or VirtualKey.GamepadDPadUp or VirtualKey.GamepadLeftThumbstickUp => (0, -1),
        VirtualKey.Down or VirtualKey.GamepadDPadDown or VirtualKey.GamepadLeftThumbstickDown => (0, 1),
        _ => (0, 0),
    };
}
