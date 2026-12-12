using Bale.Core.Connection;
using Bale.Core.Layout;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Windows.UI.Text;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Automation;
using Windows.UI.Xaml.Automation.Peers;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Media;
using Windows.UI.Xaml.Navigation;

namespace Bale.Xbox;

/// <summary>
/// Settings › Accounts (ui-pages.md B.2 item 8 and TVAccountsSettingsView.swift). A single column grouped by server,
/// with sign-out and removal confirmations. Switching saved accounts happens on the Change Account page.
/// </summary>
public sealed partial class ServerListPage : Page, IBackHandler, IRestoresFocus
{
    private static LayoutTokens Tokens => LayoutV2.Tokens;
    private static double RowPadding => 8 * Tokens.Unit;
    private static readonly SolidColorBrush RestFill = new(LayoutV2.FromArgb(LayoutColors.FillOnDark))
        { Opacity = LayoutColors.RestFillOpacity };
    private static readonly SolidColorBrush FocusedFill = Brush(LayoutColors.FocusedFill);
    private static readonly SolidColorBrush PrimaryText = Brush(LayoutColors.TextPrimary);
    private static readonly SolidColorBrush FocusedText = Brush(LayoutColors.FocusedText);
    private static readonly SolidColorBrush ValueText = Brush(LayoutColors.TextQuaternary);
    private static readonly SolidColorBrush FocusedValueText = Brush(0xFF555555); // x-accounts focused value
    private static readonly SolidColorBrush DestructiveText = Brush(LayoutColors.DestructiveOnDark);
    private static readonly SolidColorBrush FocusedDestructiveText = Brush(LayoutColors.DestructiveOnLight);

    private readonly List<(Button Button, string Key)> _buttons = [];
    private readonly StackPanel _rows = new();
    private readonly ScrollViewer _scroller = new();
    private readonly TextBlock _description = new();
    private const string PageTitle = "Accounts";
    // The title, the list and the description: what the Rust page draws instead.
    private FrameworkElement[] _xamlParts = [];
    // Each row's words and action, for the Rust page (debug switch rust-settings).
    private readonly Dictionary<Button, (string Label, string Value, bool Destructive, string Description, Action Select)> _rowLines = [];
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
        Build();
        AccentGradient.Attach(Root);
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
#if DEBUG_SERVER
        CloseRust();
#endif
        Prompt.Hide();
        ClearPrompt();
        base.OnNavigatedFrom(args);
    }

    private void Build()
    {
        UseLayoutRounding = false;
        Root.Background = Brush(LayoutColors.PageBackground);
        var width = Tokens.Snap(Tokens.ContentWidth * 0.6); // x-accounts: 60% of the content span.
        var rightInset = Tokens.Platform.Width - Tokens.ContentLeft - width;
        var title = Text(PageTitle, Tokens.PageTitle, PrimaryText);
        title.FontWeight = FontWeights.Bold;
        title.VerticalAlignment = VerticalAlignment.Top;
        title.Margin = new Thickness(Tokens.ContentLeft, Tokens.GridTitleLine.Top, rightInset, 0);
        Root.Children.Insert(0, title);

        var reach = Tokens.FocusReach;
        var descriptionTop = Tokens.SafeBottom - Tokens.SettingsDescriptionHeight;
        _scroller.VerticalScrollBarVisibility = ScrollBarVisibility.Hidden;
        _scroller.HorizontalScrollMode = ScrollMode.Disabled;
        _scroller.IsTabStop = false;
        _scroller.Width = width + 2 * reach;
        _scroller.Content = _rows;
        _rows.Spacing = Tokens.GapSmall;
        _rows.Padding = new Thickness(reach, Tokens.GapSmall, reach, reach);
        SettingsScroll.OwnBringIntoView(_rows);
        var viewport = VerticalListFadeHost.Wrap(_scroller, Tokens.ButtonHeight + Tokens.GapSmall,
            new Thickness(Tokens.ContentLeft - reach, Tokens.GridFirstArtTop - Tokens.GapSmall, 0,
                Tokens.Platform.Height - descriptionTop + Tokens.GapSmall));
        viewport.HorizontalAlignment = HorizontalAlignment.Left;
        Root.Children.Insert(1, viewport);

        _description.FontFamily = LayoutV2.Inter;
        _description.FontSize = Tokens.Caption.Size;
        _description.LineHeight = Tokens.Caption.LineHeight;
        _description.LineStackingStrategy = LineStackingStrategy.BlockLineHeight;
        _description.Foreground = Brush(LayoutColors.TextSecondary);
        _description.VerticalAlignment = VerticalAlignment.Top;
        _description.TextWrapping = TextWrapping.Wrap;
        _description.TextTrimming = TextTrimming.WordEllipsis;
        _description.MaxLines = LayoutTokens.SettingsDescriptionLines;
        _description.Margin = new Thickness(Tokens.ContentLeft, descriptionTop, rightInset, 0);
        AutomationProperties.SetLiveSetting(_description, AutomationLiveSetting.Polite);
        Root.Children.Insert(2, _description);
        _xamlParts = [title, viewport, _description];
    }

    private void Populate()
    {
        _error = null;
        _description.Text = string.Empty;
        _rows.Children.Clear();
        _buttons.Clear();
        _rowLines.Clear();

        var groups = Servers.Groups;
        foreach (var group in groups)
        {
            var server = group.Server;
            var header = Text(server.DisplayName.ToUpperInvariant(), Tokens.Caption, Brush(LayoutColors.TextTertiary));
            header.CharacterSpacing = 60; // .06 em in x-accounts.
            header.Margin = new Thickness(RowPadding, _buttons.Count > 0 ? Tokens.GapMedium : 0, 0, 0);
            _rows.Children.Add(header);

            foreach (var account in group.Accounts)
                Add(AccountsSettings.AccountKey(account), account.DisplayName, AccountsSettings.AccountValue(account),
                    AccountsSettings.AccountDescription, () => SelectAccount(account));

            Add(AccountsSettings.AddAccountKey(server), AccountsSettings.AddAccountLabel(server), string.Empty,
                AccountsSettings.AddAccountDescription, () => AddAccount(server));
            Add(AccountsSettings.RemoveServerKey(server), AccountsSettings.RemoveServer, string.Empty,
                AccountsSettings.RemoveServerDescription, () => ConfirmRemove(server), destructive: true);
        }

        var addServer = Add(AccountsSettings.AddServerKey, AccountsSettings.AddServer, string.Empty,
            AccountsSettings.AddServerDescription, OnAddServer);
        // With no header, leave room for the only row's focus ring at the top of the clip.
        addServer.Margin = LayoutV2.TopGap(groups.Count > 0 ? Tokens.GapMedium : Tokens.FocusReach);

        if (!_buttons.Any(row => row.Key == _lastKey)) _lastKey = AccountsSettings.EntryKey(groups);
#if DEBUG_SERVER
        SyncRust();
#endif
        RestoreFocus();
    }

    private Button Add(string key, string label, string value, string description, Action select, bool destructive = false)
    {
        var content = new Grid();
        content.ColumnDefinitions.Add(new ColumnDefinition());
        content.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        content.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        var labelText = RowText(label, 0);
        if (value.Length != 0) labelText.Margin = new Thickness(0, 0, Tokens.GapSmall, 0);
        var valueText = RowText(value, 1);
        var chevron = RowText(destructive ? string.Empty : "›", 2);
        if (value.Length != 0) chevron.Margin = new Thickness(Tokens.GapSmall, 0, 0, 0);

        var button = new Button
        {
            Height = Tokens.ButtonHeight,
            HorizontalAlignment = HorizontalAlignment.Stretch,
            FontFamily = LayoutV2.Inter,
        };
        var surface = LayoutV2.Button(button, RowTemplateSource.Template, content, Tokens.ButtonRadius,
            RestFill, new Thickness(RowPadding, 0, RowPadding, 0));
        AutomationProperties.SetName(button, value.Length == 0 ? label : $"{label}, {value}");
        AutomationProperties.SetHelpText(button, description);

        Paint(false);
        button.GotFocus += (_, _) =>
        {
            _lastKey = key;
            _description.Text = _error ?? description;
            Paint(true);
            FocusRetry.Until(this, () => !_active || button.FocusState == FocusState.Unfocused ||
                SettingsScroll.Reveal(_scroller, _rows, button, animate: true));
        };
        button.LostFocus += (_, _) => Paint(false);
        button.Click += (_, _) =>
        {
            if (!_active || _busy || Prompt.IsOpen) return;
            _error = null;
            _description.Text = description;
            select();
        };
        _buttons.Add((button, key));
        _rowLines[button] = (label, value, destructive, description, select);
        _rows.Children.Add(button);
        return button;

        TextBlock RowText(string text, int column)
        {
            var block = Text(text, Tokens.Body, ValueText);
            block.VerticalAlignment = VerticalAlignment.Center;
            Grid.SetColumn(block, column);
            content.Children.Add(block);
            return block;
        }

        void Paint(bool focused)
        {
            surface.Background = focused ? FocusedFill : RestFill;
            labelText.FontWeight = focused ? FontWeights.SemiBold : FontWeights.Medium;
            labelText.Foreground = destructive
                ? focused ? FocusedDestructiveText : DestructiveText
                : focused ? FocusedText : PrimaryText;
            chevron.Foreground = valueText.Foreground = focused ? FocusedValueText : ValueText;
        }
    }

    private static TextBlock Text(string text, LayoutText font, Brush foreground)
    {
        var block = new TextBlock { Text = text, FontFamily = LayoutV2.Inter, Foreground = foreground };
        LayoutV2.TextLine(block, font);
        return block;
    }

    private static SolidColorBrush Brush(uint color) => new(LayoutV2.FromArgb(color));

    public void RestoreFocus()
    {
#if DEBUG_SERVER
        if (FocusRust()) return;
#endif
        FocusRetry.Until(_rows, () =>
        {
            if (!_active || Prompt.IsOpen) return true;
            var button = _buttons.FirstOrDefault(row => row.Key == _lastKey).Button;
            return button is null || button.Focus(FocusState.Programmatic);
        });
    }

    private void OnPreviewKeyDown(object sender, KeyRoutedEventArgs args)
    {
        if (Prompt.IsOpen) return;
#if DEBUG_SERVER
        if (RustHasFocus) return;
#endif
        var vertical = SettingsInput.VerticalStep(args.Key);
        if (vertical == 0 && SettingsInput.HorizontalStep(args.Key) == 0) return;
        args.Handled = true;
        if (_busy || vertical == 0) return;
        var focused = FocusManager.GetFocusedElement() as Button;
        var index = _buttons.FindIndex(row => ReferenceEquals(row.Button, focused));
        if (index < 0) { RestoreFocus(); return; }
        if (index == 0 && vertical < 0 && BackBar.FocusFrom(_buttons[index].Button))
        {
            _description.Text = string.Empty;
            return;
        }
        var next = Math.Clamp(index + vertical, 0, _buttons.Count - 1);
        if (next == index) return;
        _error = null;
        _buttons[next].Button.Focus(FocusState.Keyboard);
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
        _description.Text = message;
#if DEBUG_SERVER
        SendRust();
#endif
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
