using System.Text.Json;
using Bale.Core.Api;
using Bale.Core.Native;
using Bale.Core.Profiles;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.UI.Xaml.Navigation;

namespace Bale.Xbox;

/// <summary>
/// What Who's watching, a profile's form and its pictures ask for (host.rs's <c>Request</c>): the PIN pad and the dialogs over
/// the page, who uses Bale from now on, and what this Xbox remembers of that.
/// </summary>
public sealed partial class RustAppPage
{
    // Made when first opened.
    private ProfilePinDialog? _pinPad;
    private SkylineModalDialog? _offer;
    private SignOutDialog? _signOut;
    private LeaveDialog? _leave;
    private bool _signingOut;
    private CancellationTokenSource? _accountRead;

    /// <summary>Who's watching, also the debug server's sample of it.</summary>
    internal bool ShowsProfiles => _entry?.Kind == RustAppEntry.ProfilesKind;

    /// <summary>One of the debug server's pages of made-up profiles.</summary>
    internal bool IsProfilePreview => _entry?.IsPreview == true;

    /// <summary>Who used Bale last, for Who's watching: a switch of the profile has already closed the one that was open.</summary>
    private static LastViewer? LastViewerOf(RustAppEntry entry) => entry is not { Kind: RustAppEntry.ProfilesKind, IsPreview: false } ? null
        : new(entry.Client.ProfileId ?? AppSettings.ProfileId ?? entry.Opened, entry.Client.Account?.Username ?? AppSettings.AccountName,
            ReadsAccount: entry.Client.Account is null, IsOfferOpen: !AppSettings.ProfileRememberOfferAnswered);

    private void OnProfileRequest(RustAppEntry entry, JsonElement request)
    {
        if (!CanOpen(entry)) return;
        switch (request.GetProperty("request").GetString())
        {
            case "cover":
                SetCover(Text(request, "cover")!, Text(request, "text"));
                break;
            case "back_button" when _bar is { } bar:
                bar.ShowBack = request.GetProperty("shown").GetBoolean();
                break;
            case "ask_pin":
                AskPin(Text(request, "title")!, request.GetProperty("profile"));
                break;
            case "checking_pin":
                _pinPad?.SetVerifying(true);
                break;
            case "refuse_pin":
                _pinPad?.ShowError(Text(request, "text")!);
                break;
            case "close_pin":
                _pinPad?.Hide(restoreFocus: false);
                break;
            case "offer":
                ShowOffer(request);
                break;
            case "edit_profile":
                Frame.Navigate(typeof(RustAppPage), RustAppEntry.ProfileEditor(entry, Text(request, "profile")));
                break;
            case "choose_picture":
                Frame.Navigate(typeof(RustAppPage), RustAppEntry.ProfilePicture(entry));
                break;
            case "go_back":
                GoBackToProfiles(entry);
                break;
            case "leave_profiles":
                LeaveProfiles(entry);
                break;
            // The rest is the signed-in viewer's.
            case var _ when entry.IsPreview:
                break;
            case "profile_count":
                Session.RecordProfileCount(entry.Client, request.GetProperty("count").GetInt32());
                break;
            case "read_account":
                _ = ReadAccountAsync(entry);
                break;
            case "save_setting" when Text(request, "setting") == "opens_last_profile":
                AppSettings.OpenProfileAutomatically = Text(request, "value") == "true";
                AppSettings.ProfileRememberOfferAnswered = true;
                break;
            case "open_profile":
                OpenProfile(entry, request);
                break;
            case "profile_saved":
                KeepSavedProfile(entry, request.GetProperty("profile"));
                break;
            case "profile_deleted":
                ForgetDeletedProfile(entry, Text(request, "id")!);
                break;
            case "change_account":
                Frame.Navigate(typeof(ChangeAccountPage));
                break;
            case "sign_out":
                ShowSignOut();
                break;
        }
    }

    // ---- The PIN pad and the dialogs

    private bool ProfilePromptIsOpen => _pinPad?.IsOpen == true || _offer?.IsOpen == true || _signOut?.IsOpen == true || _leave?.IsOpen == true;

    /// <summary>Back while something is open over the page. "Leave Bale?" stays: it takes its own Back.</summary>
    private bool DismissProfilePrompt() =>
        _leave?.IsOpen == true || _offer?.Dismiss() == true || _signOut?.Dismiss() == true || _pinPad?.Dismiss() == true;

    private void HideProfilePrompts()
    {
        _pinPad?.Hide(restoreFocus: false);
        _signOut?.Hide();
        _offer?.Hide();
        _leave?.Hide();
    }

    private void AskPin(string title, JsonElement profile)
    {
        if (_pinPad is null)
        {
            _pinPad = new ProfilePinDialog();
            _pinPad.PinEntered += digits => _entry?.Page.TellPin(digits);
            _pinPad.Dismissed += () => _entry?.Page.Tell("pin_left");
            Root.Children.Add(_pinPad);
        }
        _pinPad.Show(new ProfileView(new Profile { Id = Text(profile, "id"), Name = Text(profile, "name") }, Picture(profile)), title);
    }

    private static Uri? Picture(JsonElement profile) => Uri.TryCreate(Text(profile, "picture"), UriKind.Absolute, out var picture) ? picture : null;

    private void ShowOffer(JsonElement request)
    {
        if (_offer is null)
        {
            _offer = new SkylineModalDialog();
            _offer.SecondaryClicked += () => _entry?.Page.Tell("confirmed");
            _offer.Dismissed += () => _entry?.Page.Tell("dismissed");
            Root.Children.Add(_offer);
        }
        _offer.ShowModal(Text(request, "title")!, Text(request, "text"), primaryLabel: Text(request, "decline")!,
            secondaryLabel: Text(request, "accept"), initialFocus: SkylineModalDialogAction.Secondary);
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
        entry.Page.Tell("signing_out");
        await Session.SignOutAsync(removeServer);
        if (!ReferenceEquals(Frame?.Content, this) || Session.Client is not null) return;
        // TvAppNavigation.kt: a kept server asks to sign in, a removed one leads to the next one that is left.
        if (MainPage.TryOpenSaved(Frame)) return;
        Frame.Navigate(typeof(MainPage));
        Frame.BackStack.Clear();
    }

    // ---- Back

    /// <summary>
    /// Back from Who's watching: to the profile that a switch has closed (ProfileSelectionView.swift), else "Leave Bale?".
    /// </summary>
    private void LeaveProfiles(RustAppEntry entry)
    {
#if DEBUG_SERVER
        if (entry.IsPreview)
        {
            if (!DebugServer.CloseAuthPreview(Frame)) TellStays();
            return;
        }
#endif
        if (Session.TryCancelProfileSwitch(Frame)) return;
        if (_leave is null)
        {
            _leave = new LeaveDialog();
            _leave.Dismissed += RestoreFocus;
            Root.Children.Add(_leave);
        }
        _leave.Show();
        TellStays();
    }

    /// <summary>Who's watching stays on screen after all.</summary>
    internal void TellStays() => _entry?.Page.Tell("stays");

    /// <summary>The page that this one was opened from; Who's watching when there is none.</summary>
    private void GoBackToProfiles(RustAppEntry entry)
    {
        if (Frame.CanGoBack) Frame.GoBack();
        else if (!entry.IsPreview && Frame.Navigate(typeof(RustAppPage), RustAppEntry.Profiles(entry.Client))) Frame.BackStack.Clear();
    }

    private void OnNavigatedFromProfiles(NavigationEventArgs e)
    {
        HideProfilePrompts();
        // Only from a profile's form and Change account is there a way back to this choice.
        var comesBack = e.SourcePageType == typeof(ChangeAccountPage) || e.Parameter is RustAppEntry { Kind: RustAppEntry.ProfileEditorKind };
        if (ShowsProfiles && !IsProfilePreview && !comesBack) Session.ForgetProfileSwitchReturn();
    }

    // ---- Who uses Bale, and what this Xbox remembers of it

    private void OpenProfile(RustAppEntry entry, JsonElement profile)
    {
        entry.Client.UseProfile(Text(profile, "id"), Text(profile, "proof"));
        Session.ProfileName = Text(profile, "name");
        Session.ProfileAvatar = Picture(profile);
        Session.ForgetProfileSwitchReturn();
        Session.Persist();
        Frame.Navigate(typeof(ShellPage));
        Frame.BackStack.Clear();
    }

    private static void KeepSavedProfile(RustAppEntry entry, JsonElement profile)
    {
        if (entry.Client.ProfileId != Text(profile, "id")) return;
        Session.ProfileName = Text(profile, "name");
        Session.ProfileAvatar = Picture(profile);
        Session.Persist();
    }

    private static void ForgetDeletedProfile(RustAppEntry entry, string id)
    {
        if (entry.Client.ProfileId == id)
        {
            entry.Client.UseProfile(null);
            Session.ProfileName = null;
            Session.ProfileAvatar = null;
        }
        if (AppSettings.ProfileId == id)
        {
            AppSettings.ProfileId = null;
            AppSettings.ProfileName = null;
            AppSettings.ProfileAvatar = null;
        }
        Session.Persist();
    }

    private async Task ReadAccountAsync(RustAppEntry entry)
    {
        using var read = new CancellationTokenSource();
        _accountRead = read;
        try
        {
            var account = await entry.Client.GetAccountAsync(read.Token);
            if (read.IsCancellationRequested || !entry.IsCurrent(Session.Client)) return;
            AppSettings.AccountName = account?.Username;
            entry.Page.TellAccount(account?.Username);
        }
        catch (OperationCanceledException) when (read.IsCancellationRequested) { }
        // The profiles stay without the account's name, such as when there is no connection.
        catch (Exception error) when (error is not ApiException { ResponseStatusCode: 401 }) { Log.Error("Profile account name", error); }
        catch (ApiException) { }
        finally { if (ReferenceEquals(_accountRead, read)) _accountRead = null; }
    }
}
