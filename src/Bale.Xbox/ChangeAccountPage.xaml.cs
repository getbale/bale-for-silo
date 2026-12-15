using Bale.Core;
using Bale.Core.Connection;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Automation;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;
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
    private readonly List<(Button Row, AccountServerGroup Group)> _rail = [];
    private readonly List<Button> _pane = [];
    private readonly Dictionary<string, (Button Card, TextBlock Detail, string? Status)> _cards = [];
    private CancellationTokenSource? _refresh;
    private IReadOnlyList<AccountServerGroup> _groups = [];
    private string? _shownServerId;
    private Button? _lastFocused;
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
        BuildLayout();
        AccentGradient.Attach(PageRoot);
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
        Populate(args.NavigationMode == NavigationMode.Back ? null : navigation?.AddAccountOn);
        // Once per opening, as the ViewModel's init: coming Back to this screen keeps the counts already read.
        if (args.NavigationMode != NavigationMode.Back) RefreshProfileCounts();
    }

    protected override void OnNavigatedFrom(NavigationEventArgs args)
    {
        _active = false;
#if DEBUG_SERVER
        CloseRust();
#endif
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

    /// <summary>New counts land on the shown cards in place, so focus and scrolling stay where they are.</summary>
    private void ShowCounts()
    {
        _groups = Servers.Groups;
        foreach (var account in _groups.SelectMany(g => g.Accounts))
        {
            if (!_cards.TryGetValue(account.Id, out var card)) continue;
            var detail = DetailLine(account);
            card.Detail.Text = detail ?? string.Empty;
            card.Detail.Visibility = detail is null ? Visibility.Collapsed : Visibility.Visible;
            AutomationProperties.SetName(card.Card, AccessibleName(account, card.Status));
        }
#if DEBUG_SERVER
        SendRust();
#endif
    }

    private static string? DetailLine(SavedAccount account) => account.NeedsSignIn ? "Sign in again"
        : account.ProfileCount is int count and > 0 ? $"{count} {(count == 1 ? "profile" : "profiles")}" : null;

    private static string AccessibleName(SavedAccount account, string? status) =>
        string.Join(", ", new[] { account.DisplayName, DetailLine(account), status }.Where(part => part is not null));

    private void Populate(string? addAccountOn)
    {
        _groups = Servers.Groups;
        _railRows.Children.Clear();
        _rail.Clear();
        _paintRail.Clear();
        foreach (var group in _groups)
        {
            var row = RailRow(group.Server.DisplayName, group.Server.Id, FocusPaneEntry);
            _rail.Add((row, group));
            _railRows.Children.Add(row);
        }
        _addServer = RailRow("Add a server", null, OnAddServer);
        _railRows.Children.Add(_addServer);
        // Focus starts on the open account, or with addAccountOn on that server's "Add an account".
        var shown = _groups.FirstOrDefault(g => g.Server.Id == addAccountOn) ?? _groups.FirstOrDefault();
        ShowServer(shown?.Server.Id);
        _lastFocused = shown is null ? _addServer : addAccountOn is not null && shown.Server.Id == addAccountOn ? _pane[^1] : PaneEntry();
#if DEBUG_SERVER
        SyncRust();
#endif
        RestoreFocus();
    }

    private void ShowServer(string? serverId)
    {
        _shownServerId = serverId;
        foreach (var paint in _paintRail.Values) paint();
        _paneRows.Children.Clear();
        _pane.Clear();
        _cards.Clear();
        // Another server's accounts start at the top.
        _paneScroller.ChangeView(null, 0, null, disableAnimation: true);
        if (_groups.FirstOrDefault(g => g.Server.Id == serverId) is not { } shown) return;
        var openId = Servers.ActiveAccount?.Id;
        foreach (var account in shown.Accounts)
        {
            var current = account.Id == openId;
            var status = current && !account.NeedsSignIn ? "Current" : null;
            var row = AccountRow(account.DisplayName, DetailLine(account), AccountsSettings.AccountInitial(account.DisplayName),
                current, () => OnAccountChosen(account), out var detail);
            AutomationProperties.SetName(row, AccessibleName(account, status));
            _cards[account.Id] = (row, detail, status);
            _pane.Add(row);
        }
        var add = AccountRow("Add an account", null, null, false, () => OnAddAccount(shown.Server), out _);
        AutomationProperties.SetName(add, $"Add an account on {shown.Server.DisplayName}");
        _pane.Add(add);
        foreach (var row in _pane) _paneRows.Children.Add(row);
    }

    /// <summary>Where Right from the rail lands: the open account, else the first one, else "Add an account".</summary>
    private Button PaneEntry()
    {
        var accounts = _groups.FirstOrDefault(g => g.Server.Id == _shownServerId)?.Accounts ?? [];
        var openId = Servers.ActiveAccount?.Id;
        for (var index = 0; index < accounts.Count; index++)
        {
            if (accounts[index].Id == openId) return _pane[index];
        }
        return _pane[0];
    }

    private void FocusPaneEntry()
    {
        if (_pane.Count > 0) PaneEntry().Focus(FocusState.Keyboard);
    }

    private Button? ShownRailRow() => _rail.FirstOrDefault(pair => pair.Group.Server.Id == _shownServerId).Row;

    public void RestoreFocus()
    {
#if DEBUG_SERVER
        if (FocusRust()) return;
#endif
        FocusRetry.Until(Root, () => !_active || (_lastFocused ?? _addServer).Focus(FocusState.Programmatic));
    }

    private void OnRowGotFocus(Button button)
    {
        _lastFocused = button;
        // Focusing a server on the rail shows its accounts.
        if (_rail.FirstOrDefault(pair => ReferenceEquals(pair.Row, button)).Group is { } group && group.Server.Id != _shownServerId)
            ShowServer(group.Server.Id);
    }

    private void OnPreviewKeyDown(object sender, KeyRoutedEventArgs args)
    {
        var vertical = SettingsInput.VerticalStep(args.Key);
        var horizontal = SettingsInput.HorizontalStep(args.Key);
        if (vertical == 0 && horizontal == 0) return;
        args.Handled = true;
        var focused = FocusManager.GetFocusedElement() as Button;
        List<Button> rail = [.. _rail.Select(pair => pair.Row), _addServer];
        if (focused is not null && rail.IndexOf(focused) is var r and >= 0)
        {
            // Up/Down stay in the rail and stop at its ends; Right enters the shown server's accounts.
            if (vertical < 0 && r == 0) BackBar.FocusFrom(focused);
            else if (vertical != 0) rail[Math.Clamp(r + vertical, 0, rail.Count - 1)].Focus(FocusState.Keyboard);
            else if (horizontal > 0) FocusPaneEntry();
        }
        else if (focused is not null && _pane.IndexOf(focused) is var p and >= 0)
        {
            if (vertical < 0 && p == 0) BackBar.FocusFrom(focused);
            else if (vertical != 0) _pane[Math.Clamp(p + vertical, 0, _pane.Count - 1)].Focus(FocusState.Keyboard);
            else if (horizontal < 0) (ShownRailRow() ?? _addServer).Focus(FocusState.Keyboard);
        }
        else
        {
            RestoreFocus();
        }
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
            if (Frame.CanGoBack && Frame.BackStack[^1].SourcePageType == typeof(ProfilesPage))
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
            ErrorText.Visibility = Visibility.Visible;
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
            ErrorText.Visibility = Visibility.Visible;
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
#if DEBUG_SERVER
        if (BackRust()) return true;
#endif
        var focused = FocusManager.GetFocusedElement() as Button;
        if (focused is not null && _pane.Contains(focused) && ShownRailRow() is { } rail)
        {
            rail.Focus(FocusState.Keyboard);
            return true;
        }
        LeavePromptHost.Show();
        return true;
    }
}
