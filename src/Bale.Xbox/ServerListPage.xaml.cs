using Bale.Core.Connection;
using Bale.Core.Layout;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Media;
using Windows.UI.Xaml.Navigation;

namespace Bale.Xbox;

/// <summary>
/// Settings › Accounts (ui-pages.md B.2 item 8 and TVAccountsSettingsView.swift). A single column grouped by server,
/// with sign-out and removal confirmations. Switching saved accounts happens on the Change Account page.
/// </summary>
public sealed partial class ServerListPage : Page, IBackHandler, IRestoresFocus
{
    /// <summary>One row: its key for focus memory, its words and its action.</summary>
    private sealed record Row(string Key, string Label, string Value, bool Destructive, string Description, Action Select);

    // The page's lines top to bottom: a server's header (Row null) or a row.
    private readonly List<(string? Header, Row? Row)> _lines = [];
    private readonly List<Row> _rows = [];
    private const string PageTitle = "Accounts";
    private Action? _confirm;
    private Action? _signInAgain;
    private string? _lastKey;
    private string? _error;
    private bool _active;
    private bool _busy;
#if DEBUG_SERVER
    // The debug server's sign-in previews: disposable fixtures, no network, vault or storage.
    private ConnectionPreview? _preview;
    private SavedServerRegistry Servers => _preview?.Servers ?? AppSettings.Servers;
    internal bool IsAuthPreview => _preview is not null;
#else
    private static SavedServerRegistry Servers => AppSettings.Servers;
#endif

    public ServerListPage()
    {
        InitializeComponent();
        Root.Background = new SolidColorBrush(LayoutV2.FromArgb(LayoutColors.PageBackground));
        AccentGradient.Attach(Root);
        InitRust();
        Prompt.Confirmed += () =>
        {
            var confirm = _confirm;
            ClearPrompt();
            confirm?.Invoke();
        };
        Prompt.SecondaryClicked += () =>
        {
            var signInAgain = _signInAgain;
            ClearPrompt();
            signInAgain?.Invoke();
        };
        Prompt.Dismissed += () => { ClearPrompt(); RestoreFocus(); };
    }

    protected override void OnNavigatedTo(NavigationEventArgs args)
    {
        base.OnNavigatedTo(args);
        _active = true;
        _busy = false;
        if (args.NavigationMode != NavigationMode.Back)
        {
#if DEBUG_SERVER
            _preview = args.Parameter as ConnectionPreview;
#endif
            _lastKey = null;
        }
        Populate();
    }

    protected override void OnNavigatedFrom(NavigationEventArgs args)
    {
        _active = false;
        CloseRust();
        _failure.Hide();
        Prompt.Hide();
        ClearPrompt();
        base.OnNavigatedFrom(args);
    }

    private void Populate()
    {
        _error = null;
        _lines.Clear();
        _rows.Clear();

        var groups = Servers.Groups;
        foreach (var group in groups)
        {
            var server = group.Server;
            _lines.Add((server.DisplayName.ToUpperInvariant(), null));

            foreach (var account in group.Accounts)
                Add(AccountsSettings.AccountKey(account), account.DisplayName, AccountsSettings.AccountValue(account),
                    AccountsSettings.AccountDescription, () => SelectAccount(account));

            Add(AccountsSettings.AddAccountKey(server), AccountsSettings.AddAccountLabel(server), string.Empty,
                AccountsSettings.AddAccountDescription, () => AddAccount(server));
            Add(AccountsSettings.RemoveServerKey(server), AccountsSettings.RemoveServer, string.Empty,
                AccountsSettings.RemoveServerDescription, () => ConfirmRemove(server), destructive: true);
        }

        Add(AccountsSettings.AddServerKey, AccountsSettings.AddServer, string.Empty,
            AccountsSettings.AddServerDescription, OnAddServer);

        if (!_rows.Any(row => row.Key == _lastKey)) _lastKey = AccountsSettings.EntryKey(groups);
        SyncRust();
        RestoreFocus();
    }

    private void Add(string key, string label, string value, string description, Action select, bool destructive = false)
    {
        var row = new Row(key, label, value, destructive, description, select);
        _rows.Add(row);
        _lines.Add((null, row));
    }

    /// <summary>Focus on the remembered row, in Rust; Retry while the error state shows.</summary>
    public void RestoreFocus()
    {
        if (_failure.Focus()) return;
        SyncRust();
        if (_rust is not { } rust || !_active || Prompt.IsOpen) return;
        var index = _rows.FindIndex(row => row.Key == _lastKey);
        if (index >= 0) rust.FocusSettings(0, index);
        FocusRetry.Until(Root, () => !_active || Prompt.IsOpen
            || (Host.Focus(FocusState.Programmatic) && Host.FocusState != FocusState.Unfocused));
    }

    private void SelectAccount(SavedAccount account)
    {
        if (!account.NeedsSignIn)
        {
            ConfirmSignOut(account);
            return;
        }

        // TVAccountsSettingsView offers renewal or the same removal confirmation used for a signed-in account.
        _signInAgain = () => SignInAgain(account);
        _confirm = () => ConfirmSignOut(account);
        Prompt.ShowModal(AccountsSettings.ExpiredTitle(account), AccountsSettings.ExpiredAccountDescription,
            secondaryLabel: AccountsSettings.SignInAgain, destructiveLabel: AccountsSettings.SignOut,
            initialFocus: SkylineModalDialogAction.Secondary, cancelLast: true);
    }

    private void ConfirmSignOut(SavedAccount account)
    {
        var onlyAccount = AccountsSettings.IsOnlyAccount(account, Servers.AccountsOn(account.ServerId));
        _confirm = () => _ = SignOutAsync(account, onlyAccount);
        Prompt.Show(AccountsSettings.SignOutTitle(account), AccountsSettings.SignOutMessage(onlyAccount), AccountsSettings.SignOut);
    }

    private void ClearPrompt()
    {
        _confirm = null;
        _signInAgain = null;
    }

    /// <summary>Sign in again: the account becomes the open one and its sign-in shows with its username.</summary>
    private void SignInAgain(SavedAccount account)
    {
#if DEBUG_SERVER
        if (_preview is not null)
        {
            Frame.Navigate(typeof(MainPage), new ConnectionNavigation(_preview, ConnectionScreen.Login));
            return;
        }
#endif
        if (Switch(account.ServerId, account.Id)) OpenSignIn();
        else RestoreFocus();
    }

    /// <summary>"Add an account on {server}": a sign-in there with no account selected.</summary>
    private void AddAccount(SavedServer server)
    {
#if DEBUG_SERVER
        if (_preview is not null)
        {
            Frame.Navigate(typeof(MainPage), new ConnectionNavigation(_preview, ConnectionScreen.Login));
            return;
        }
#endif
        if (Switch(server.Id, null)) OpenSignIn();
    }

    private bool Switch(string serverId, string? accountId)
    {
        try
        {
            Session.SwitchAccount(serverId, accountId);
            return true;
        }
        catch (Exception ex)
        {
            Log.Info($"Account change failed type={ex.GetType().Name}");
            ShowError("Couldn't change to that account. Try again.");
            return false;
        }
    }

    /// <summary>The screens behind belonged to the old account; Back from the sign-in returns here.</summary>
    private void OpenSignIn()
    {
        _busy = true;
        Frame.BackStack.Clear();
        Frame.Navigate(typeof(MainPage), MainPage.AccountSignIn);
    }

    private async Task SignOutAsync(SavedAccount account, bool removeServer)
    {
        if (!_active || _busy) return;
        var accounts = Servers.AccountsOn(account.ServerId);
        if (!accounts.Any(saved => saved.Id == account.Id))
        {
            Populate();
            return;
        }
        if (removeServer != AccountsSettings.IsOnlyAccount(account, accounts))
        {
            ConfirmSignOut(account);
            return;
        }
        _busy = true;
        try
        {
#if DEBUG_SERVER
            if (_preview is not null)
            {
                Servers.RemoveAccount(account.Id, removeServer);
                Populate();
                return;
            }
#endif
            var wasOpen = Servers.ActiveAccount?.Id == account.Id;
            await Session.SignOutAccountAsync(account, removeServer);
            if (!_active) return;
            if (wasOpen) ResolveActive();
            else Populate();
        }
        catch (Exception ex)
        {
            Log.Info($"Account sign-out failed type={ex.GetType().Name}");
            if (_active)
            {
                ShowError("Silo couldn't sign out of that account. Please try again.");
                RestoreFocus();
            }
        }
        finally
        {
            _busy = false;
        }
    }

    private void ConfirmRemove(SavedServer server)
    {
        var accounts = Servers.AccountsOn(server.Id);
        _confirm = () => RemoveServer(server);
        Prompt.ShowModal(AccountsSettings.RemoveServerTitle(server), AccountsSettings.RemoveServerMessage(accounts),
            destructiveLabel: AccountsSettings.RemoveServer, scrollMessageWithDirections: true);
    }

    private void RemoveServer(SavedServer server)
    {
        try
        {
#if DEBUG_SERVER
            if (_preview is not null)
            {
                Servers.Remove(server.Id);
                Populate();
                return;
            }
#endif
            if (Session.RemoveServer(server.Id))
            {
                ResolveActive();
                return;
            }
            Populate();
        }
        catch (Exception ex)
        {
            Log.Info($"Saved server removal failed type={ex.GetType().Name}");
            ShowError("Signing out of one of its accounts didn't finish, so the server is still saved. Try again.");
            RestoreFocus();
        }
    }

    private void OnAddServer()
    {
        // Keep the signed-in page/session until a successful probe and (for HTTP) explicit consent.
#if DEBUG_SERVER
        if (_preview is not null)
        {
            Frame.Navigate(typeof(MainPage), new ConnectionNavigation(_preview));
            return;
        }
#endif
        Frame.Navigate(typeof(MainPage), MainPage.ServerEntry);
    }

    private void ResolveActive()
    {
        Frame.Navigate(typeof(MainPage));
        Frame.BackStack.Clear(); // No journal entry may reopen the old account's UI/profile.
    }

    private void ShowError(string message)
    {
        _error = message;
        SendRust();
    }

    public bool OnBack()
    {
        if (Prompt.Dismiss() || _busy) return true;
#if DEBUG_SERVER
        if (IsAuthPreview && DebugServer.CloseAuthPreview(Frame)) return true;
#endif
        // TvAppNavigation.kt: a change here that left no profile open goes to what opens next, not the old pages.
#if DEBUG_SERVER
        var back = _preview is not null || Session.Client is not null;
#else
        var back = Session.Client is not null;
#endif
        if (Frame.CanGoBack && back) Frame.GoBack();
        else ResolveActive();
        return true;
    }
}
