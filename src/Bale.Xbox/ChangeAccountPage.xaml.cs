using Bale.Core;
using Bale.Core.Connection;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Navigation;

namespace Bale.Xbox;

/// <summary>
/// Change account: the saved servers, and the shown server's accounts beside them. Choosing another account makes it
/// the open one and opens its picker, which waits for a choice; one that must sign in again opens sign-in with its
/// username; "Add an account" signs in on that server. It is the root screen while no account is open but another has
/// a session, and at a launch that asks who's watching with several accounts saved. While it is open every saved
/// account's profile count is refreshed once in the background (AccountProfilesRefresher.kt).
/// </summary>
public sealed partial class ChangeAccountPage : Page, IBackHandler, IRestoresFocus, ILeaveHost
{
    private CancellationTokenSource? _refresh;
    private IReadOnlyList<AccountServerGroup> _groups = [];
    // Focus memory in the Rust page: a server (Row -1; Category = the server count for "Add a server") or a row of the
    // shown server's accounts ("Add an account" after them).
    private (int Category, int Row) _place;
    // The same by identity, for the way back from sign-in (behavior-spec RT-2, RT-5).
    private string? _lastKey;
    private bool _active;
    private bool _changing;
#if DEBUG_SERVER
    // The debug server's sign-in previews: disposable fixtures, no network, vault or storage.
    private ConnectionPreview? _preview;
    private SavedServerRegistry Servers => _preview?.Servers ?? AppSettings.Servers;
    internal bool IsAuthPreview => _preview is not null;
#else
    private static SavedServerRegistry Servers => AppSettings.Servers;
#endif

    public ChangeAccountPage()
    {
        InitializeComponent();
        TopBar.Attach(this, tagline: "a client for Silo");
        AccentGradient.Attach(PageRoot);
        InitRust();
        // Loaded, not OnNavigatedTo: a launch clears the back stack after navigating here.
        Loaded += (_, _) => TopBar.ShowBack = !IsRoot;
    }

    /// <summary>Nothing behind it: no profile is open, so Back steps from the accounts to the rail, then leaves.</summary>
    private bool IsRoot => !Frame.CanGoBack;

    protected override void OnNavigatedTo(NavigationEventArgs args)
    {
        base.OnNavigatedTo(args);
        _active = true;
        _changing = false;
        var navigation = args.Parameter as AccountsNavigation;
#if DEBUG_SERVER
        _preview = navigation?.Preview; // Back navigation restores the same parameter.
#endif
        ErrorText.Visibility = Visibility.Collapsed;
        var returning = args.NavigationMode == NavigationMode.Back;
        if (!returning) _lastKey = null;
        Populate(returning ? null : navigation?.AddAccountOn);
        // Once per opening, as the ViewModel's init: coming Back to this screen keeps the counts already read.
        if (!returning) RefreshProfileCounts();
    }

    protected override void OnNavigatedFrom(NavigationEventArgs args)
    {
        _active = false;
        CloseRust();
        _failure.Hide();
        _refresh?.Cancel();
        _refresh = null;
        base.OnNavigatedFrom(args);
    }

    /// <summary>
    /// TvChangeAccountViewModel.kt init: the cards show each account's last known count at once, then every saved
    /// account's profile list is read once in the background, each with its own saved session. An unreachable server
    /// or a refused session keeps its count; nothing signs out, marks "Sign in again" or prompts. Previews use the
    /// fixture's counts, with no network.
    /// </summary>
    private async void RefreshProfileCounts()
    {
        _refresh?.Cancel();
        var cancel = _refresh = new CancellationTokenSource();
        try
        {
            var servers = Servers;
            AccountProfileCountSource source;
#if DEBUG_SERVER
            if (_preview is not null) source = _preview.ProfileCounts;
            else
#endif
            {
                var identity = DeviceIdentity.Current();
                source = AccountProfilesRefresher.FromSavedSessions(servers, VaultAccountCredentials.Instance, url => new SiloClient(url, identity));
            }
            var changed = await Task.Run(() => new AccountProfilesRefresher(servers, source).RefreshAllAsync(cancel.Token));
            if (!_active || cancel.IsCancellationRequested || !ReferenceEquals(servers, Servers)) return;
            Log.Info($"Account profile counts refreshed changed={changed.Count}");
            if (changed.Count > 0) ShowCounts();
        }
        catch (Exception ex)
        {
            Log.Info($"Account profile refresh failed type={ex.GetType().Name}");
        }
    }

    /// <summary>New counts land on the shown rows in place, so focus and scrolling stay where they are.</summary>
    private void ShowCounts()
    {
        _groups = Servers.Groups;
        SendRust();
    }

    private static string? DetailLine(SavedAccount account) => account.NeedsSignIn ? "Sign in again"
        : account.ProfileCount is int count and > 0 ? $"{count} {(count == 1 ? "profile" : "profiles")}" : null;

    private void Populate(string? addAccountOn)
    {
        _groups = Servers.Groups;
        // Focus returns to where it was, else starts on the open account, or with addAccountOn on that server's "Add an
        // account".
        var shown = _groups.FirstOrDefault(g => g.Server.Id == addAccountOn) ?? _groups.FirstOrDefault();
        if (AccountsSettings.PlaceOf(_groups, _lastKey) is { } kept) _place = kept;
        else if (shown is null) _place = (_groups.Count, -1);
        else
        {
            var category = _groups.ToList().IndexOf(shown);
            _place = (category, addAccountOn is not null && shown.Server.Id == addAccountOn ? shown.Accounts.Count : PaneEntry(shown));
        }
        SyncRust();
        RestoreFocus();
    }

    /// <summary>Where Right from the rail lands: the open account, else the first one, else "Add an account".</summary>
    private int PaneEntry(AccountServerGroup group)
    {
        var openId = Servers.ActiveAccount?.Id;
        for (var index = 0; index < group.Accounts.Count; index++)
        {
            if (group.Accounts[index].Id == openId) return index;
        }
        return 0;
    }

    /// <summary>Focus on the remembered server or row, in Rust; Retry while the error state shows.</summary>
    public void RestoreFocus()
    {
        if (_failure.Focus()) return;
        SyncRust();
        if (_rust is not { } rust || !_active) return;
        rust.FocusSettings(_place.Category, _place.Row);
        FocusRetry.Until(PageRoot, () => !_active || LeavePromptHost.IsOpen
            || (Host.Focus(FocusState.Programmatic) && Host.FocusState != FocusState.Unfocused));
    }

    private void OnAccountChosen(SavedAccount account)
    {
        if (_changing || !_active) return;
#if DEBUG_SERVER
        if (_preview is not null)
        {
            Servers.ActivateAccount(account.ServerId, account.Id);
            Populate(null);
            return;
        }
#endif
        var isOpen = Servers.ActiveAccount?.Id == account.Id;
        if (isOpen && !account.NeedsSignIn && Session.Client is not null)
        {
            // AppRouter+Accounts.swift showCurrentAccountPicker: reuse the picker when it opened Change Account.
            if (Frame.CanGoBack && Frame.BackStack[^1].Parameter is RustAppEntry { Kind: RustAppEntry.ProfilesKind })
            {
                Frame.GoBack();
                Frame.ForwardStack.Clear();
            }
            else Session.SwitchProfile(Frame);
            return;
        }
        _changing = true;
        try
        {
            if (!isOpen) Session.SwitchAccount(account.ServerId, account.Id);
        }
        catch (Exception ex)
        {
            _changing = false;
            Log.Info($"Account change failed type={ex.GetType().Name}");
            ShowAccountError();
            return;
        }
        if (account.NeedsSignIn)
        {
            OpenSignIn();
            return;
        }
        // Everything behind belonged to the old account; its picker waits for a choice.
        if (MainPage.TryOpenSaved(Frame, choose: true)) return;
        Frame.Navigate(typeof(MainPage), MainPage.AccountChosen);
        Frame.BackStack.Clear();
    }

    /// <summary>"Add an account": the server becomes active with no account open, then sign-in starts there.</summary>
    private void OnAddAccount(SavedServer server)
    {
        if (_changing || !_active) return;
#if DEBUG_SERVER
        if (_preview is not null)
        {
            Frame.Navigate(typeof(MainPage), new ConnectionNavigation(_preview, ConnectionScreen.Login));
            return;
        }
#endif
        _changing = true;
        try
        {
            Session.SwitchAccount(server.Id, null);
        }
        catch (Exception ex)
        {
            _changing = false;
            Log.Info($"Add account failed type={ex.GetType().Name}");
            ShowAccountError();
            return;
        }
        OpenSignIn();
    }

    /// <summary>Sign-in over this screen: Back from it returns here, never to the old account's pages.</summary>
    private void OpenSignIn()
    {
        Frame.BackStack.Clear();
        Frame.Navigate(typeof(MainPage), MainPage.AccountSignIn);
    }

    private void OnAddServer()
    {
        if (_changing) return;
        // The existing server setup flow keeps the open session until a server is committed.
#if DEBUG_SERVER
        if (_preview is not null)
        {
            Frame.Navigate(typeof(MainPage), new ConnectionNavigation(_preview));
            return;
        }
#endif
        Frame.Navigate(typeof(MainPage), MainPage.ServerEntry);
    }

    public LeaveDialog LeavePrompt => LeavePromptHost;

    public bool OnBack()
    {
#if DEBUG_SERVER
        if (IsAuthPreview && DebugServer.CloseAuthPreview(Frame)) return true;
#endif
        if (LeavePromptHost.IsOpen) return true;
        if (!IsRoot)
        {
            Frame.GoBack();
            return true;
        }
        // Root: Back steps from the accounts to the rail first (Roku), and leaves Silo from the rail.
        if (BackRust()) return true;
        LeavePromptHost.Show();
        return true;
    }
}
