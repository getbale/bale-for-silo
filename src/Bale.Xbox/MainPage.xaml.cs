using Bale.Core;
using Bale.Core.Api.Models;
using Bale.Core.Auth;
using Bale.Core.Connection;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Windows.UI.Core;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Navigation;

namespace Bale.Xbox;

/// <summary>The sign-in pages (ui-pages.md B.2 item 9): server address, HTTP consent, then a phone code or a password.</summary>
public sealed partial class MainPage : Page, IBackHandler, IRestoresFocus, ILeaveHost
{
    public const string SessionExpired = "session-expired";
    public const string ServerEntry = "server-entry";
    /// <summary>An account was chosen on Change Account: restore it and let its picker wait for a choice.</summary>
    public const string AccountChosen = "account-chosen";
    /// <summary>Sign-in opened from Change Account (Add an account / Sign in again): Back returns there.</summary>
    public const string AccountSignIn = "account-sign-in";
    private static bool _launchResolved;
    private CancellationTokenSource? _pairing;
    private CancellationTokenSource? _loginLife;
    private Uri? _loginServer;
    private bool _active;
    private bool _connecting;
    private bool _expiredNotice;
    private bool _chooseProfile;
    private bool _fromAccounts;
    private bool _sessionAdopted;
    private readonly FieldKeyboard _keyboard;
    private Button? _httpPromptOpener;
#if DEBUG_SERVER
    // The debug server's sign-in previews (ShowPreview): disposable fixtures, no network, vault or storage.
    private ConnectionPreview? _preview;
    private SavedServerRegistry Servers => _preview?.Servers ?? AppSettings.Servers;
    internal bool IsAuthPreview => _preview is not null;
#else
    private static SavedServerRegistry Servers => AppSettings.Servers;
#endif

    public MainPage()
    {
        InitializeComponent();
        AccentGradient.Attach(PageRoot);
        BuildLayout();
        _keyboard = new(AuthLayout);
        HttpPrompt.Confirmed += OnHttpConfirmed;
        HttpPrompt.Dismissed += OnHttpDismissed;
    }

    /// <summary>
    /// Opens the page a saved account leads to (Change Account, Who's watching or Home) without showing this one.
    /// False when this page has something to ask: an address, consent for HTTP, or a sign-in.
    /// </summary>
    /// <param name="choose">An account was just chosen on Change Account: its picker waits for a choice.</param>
    internal static bool TryOpenSaved(Frame frame, bool choose = false)
    {
        try
        {
            var launch = !_launchResolved;
            _launchResolved = true;
            var servers = AppSettings.Servers;
            var route = servers.Route(selectionRequired: launch && !AppSettings.OpenProfileAutomatically, AppSettings.HasRefreshToken);
            if (route == AccountRoute.ChangeAccount)
            {
                Log.Info($"Connection route={route} launch={launch}");
                frame.Navigate(typeof(ChangeAccountPage));
                frame.BackStack.Clear();
                return true;
            }
            if (route != AccountRoute.Restore || !ServerAddress.TryParse(AppSettings.ServerUrl ?? string.Empty, out var server)
                || servers.RequiresHttpApproval(server)
                || servers.ActiveAccount is not { NeedsSignIn: false } account
                || AppSettings.LoadRefreshToken(account) is not { } refresh) return false;
            Log.Info($"Connection route={route} launch={launch}");
            Session.Restore(server, account, refresh); // Local adoption only, including the migrated access/profile proof.
            Session.ContinueToHome(frame, choose);
            return true;
        }
        catch (Exception ex)
        {
            // This page reads the registry again and reports what is wrong with it.
            Log.Info($"Saved account open failed type={ex.GetType().Name}");
            return false;
        }
    }

    protected override async void OnNavigatedTo(NavigationEventArgs args)
    {
        base.OnNavigatedTo(args);
        _active = true;
        _keyboard.Attach();
        try
        {
#if DEBUG_SERVER
            if (args.Parameter is ConnectionNavigation preview)
            {
                ShowPreview(preview);
                return;
            }
#endif
            var parameter = args.Parameter as string;
            var launch = !_launchResolved;
            _launchResolved = true;
            _expiredNotice = parameter == SessionExpired;
            _chooseProfile = parameter == AccountChosen;
            _fromAccounts = parameter == AccountSignIn;
            if (parameter == ServerEntry)
            {
                ShowServerEntry(null);
                return;
            }
            // TvAppNavigation.kt start destination with multi-account spec §4.2: Every Time at a cold launch with two
            // or more saved accounts starts at Change Account; so does no open account while another has a session.
            var route = _expiredNotice || _fromAccounts ? AccountRoute.SignIn
                : Servers.Route(selectionRequired: launch && !AppSettings.OpenProfileAutomatically, AppSettings.HasRefreshToken);
            Log.Info($"Connection route={route} launch={launch}");
            if (route == AccountRoute.ChangeAccount)
            {
                await Task.Yield();
                if (!_active) return;
                Frame.Navigate(typeof(ChangeAccountPage));
                Frame.BackStack.Clear();
                return;
            }
            if (route == AccountRoute.ServerEntry || !ServerAddress.TryParse(AppSettings.ServerUrl ?? string.Empty, out var server))
            {
                ShowServerEntry(null);
                return;
            }
            await ResolveServerAsync(server);
        }
        catch (Exception ex)
        {
            // A corrupt/unwritable registry must not be replaced with empty state or destroy vault entries.
            Log.Info($"Connection startup blocked type={ex.GetType().Name}");
            StopConnectionWork();
            ShowServerEntry(null, "Unable to load the saved server list. Your saved session has not been removed.", discover: false);
            ConnectButton.IsEnabled = false;
        }
    }

    protected override void OnNavigatedFrom(NavigationEventArgs args)
    {
        _active = false;
#if DEBUG_SERVER
        CloseRust();
#endif
        StopConnectionWork();
        _keyboard.Detach();
        base.OnNavigatedFrom(args);
    }

    private void StopConnectionWork()
    {
        _pairing?.Cancel();
        _loginLife?.Cancel();
        _probeLife?.Cancel();
        StopDiscovery();
        HttpPrompt.Hide();
        _httpPromptOpener = null;
        _pendingServer = null;
        ClearPassword();
        _nearby = [];
        NearbyPanel.Visibility = Visibility.Collapsed;
        SetPasswordBusy(false);
        _rowMemory.Clear();
    }

    private async Task ResolveServerAsync(Uri server)
    {
        _loginServer = server;
        if (Servers.RequiresHttpApproval(server))
        {
            // Consent is deliberately not inferred from legacy tokens: keep them, never send them yet.
            ShowServerEntry(ServerAddress.ToBaseUrl(server));
            _pendingServer = new ServerSetupResult(server);
            _pendingActivation = false;
            Log.Info("HTTP credential gate awaiting exact-origin consent");
            ShowHttpPrompt(server);
            return;
        }
        if (!_expiredNotice
#if DEBUG_SERVER
            && _preview is null
#endif
            && Servers.ActiveAccount is { NeedsSignIn: false } account && AppSettings.LoadRefreshToken(account) is { } refresh)
        {
            StopDiscovery();
            Session.Restore(server, account, refresh); // Local adoption only, including the migrated access/profile proof.
            await Task.Yield();
            if (_active) Session.ContinueToHome(Frame, _chooseProfile);
            return;
        }
        await StartLoginAsync(server);
    }

    /// <param name="stay">Ask for a new code on the page that is showing, keeping a half-typed password.</param>
    private async Task StartLoginAsync(Uri server, bool stay = false)
    {
        _pairing?.Cancel();
        _loginLife?.Cancel();
        _loginLife?.Dispose();
        var lifetime = _loginLife = new CancellationTokenSource();
        _sessionAdopted = false;
        _loginServer = server;
        _passwordOnly = false;
        _options = new SignInOptions();
        SetPasswordBusy(false);
        StopDiscovery();
        ResetCodeCard(server);
        if (stay && PasswordOpen) ShowPasswordScreen(keepFocus: true);
        else
        {
            _codeNotice = null;
            ShowCodeScreen();
        }
#if DEBUG_SERVER
        if (_preview is not null)
        {
            await ShowPreviewCodeAsync();
            return;
        }
#endif
        if (Servers.RequiresHttpApproval(server)) throw new InvalidOperationException("HTTP approval is required.");
        var client = Session.Client is { } current && current.Server == server ? current : Session.Connect(server);
        _ = RefreshServerBrandingAsync(server, lifetime);
        try
        {
            using var options = new PasswordSignIn(server, DeviceIdentity.Current());
            var discoveredOptions = await options.GetOptionsAsync(lifetime.Token);
            if (!IsLoginCurrent(lifetime)) return;
            _options = discoveredOptions;
            if (!_options.PasswordAvailable && PasswordOpen) ShowCodeScreen();
            else UpdatePage();
            Log.Info($"Sign-in providers password={_options.PasswordAvailable}");
            var capability = await client.DeviceLogin.GetCapabilityAsync(lifetime.Token);
            if (!IsLoginCurrent(lifetime)) return;
            _passwordOnly = capability?.State != DeviceLoginCapability_state.Available;
            Log.Info($"Sign-in device capability available={!_passwordOnly}");
            if (_passwordOnly && _options.PasswordAvailable) ShowPasswordScreen();
            else if (_passwordOnly) ShowCodeFailure("This server doesn't have sign-in with a code turned on.", "Try again");
            else await StartPairingAsync(server);
        }
        catch (OperationCanceledException) when (lifetime.IsCancellationRequested) { }
        catch (Exception ex)
        {
            Log.Info($"Sign-in capability unavailable type={ex.GetType().Name}");
            if (IsLoginCurrent(lifetime)) ShowCodeFailure("Couldn't get a sign-in code.", "Try again");
        }
    }

    private async Task StartPairingAsync(Uri server)
    {
#if DEBUG_SERVER
        if (_preview is not null)
        {
            ResetCodeCard(server);
            await ShowPreviewCodeAsync();
            return;
        }
#endif
        _pairing?.Cancel();
        using var pairing = CancellationTokenSource.CreateLinkedTokenSource(_loginLife!.Token);
        _pairing = pairing;
        var client = Session.Client!;
        DeviceLoginTicket? ticket = null;
        var approved = false;
        ResetCodeCard(server);
        try
        {
            var identity = DeviceIdentity.Current();
            var renewed = false;
            while (IsCurrent(pairing))
            {
                ticket = await client.DeviceLogin.StartAsync(identity.DeviceName, identity.Platform, pairing.Token);
                if (!IsCurrent(pairing)) return;
                await ShowCodeAsync(ticket, pairing, renewed);
                if (!IsCurrent(pairing)) return;
                var result = await client.DeviceLogin.WaitForApprovalAsync(ticket,
                    onOpened: () => _ = Dispatcher.RunAsync(CoreDispatcherPriority.Normal, () =>
                    {
                        if (IsCurrent(pairing)) PairingStatus.Text = "Continue on your phone";
                    }), cancellationToken: pairing.Token);
                // A password on its way to the server goes first: an approval waits for it, and stands if it fails.
                while (result.Outcome == DeviceLoginOutcome.Approved && _passwordFlight is { } flight) await flight.Task;
                if (!IsCurrent(pairing)) return;
                switch (result.Outcome)
                {
                    case DeviceLoginOutcome.Approved:
                        approved = true;
                        CompleteSignIn(client, result.Tokens!, result.ProfileId, result.ProfileToken, fromCode: true);
                        return;
                    case DeviceLoginOutcome.Expired:
                        renewed = true;
                        QrImage.Source = null;
                        CodeText.Text = ActivateText.Text = string.Empty;
                        CodeLoadingRing.Visibility = Visibility.Visible;
                        CodeLoadingRing.IsActive = true;
                        PairingStatus.Text = "Getting a sign-in code…";
                        break;
                    case DeviceLoginOutcome.Denied:
                        ShowCodeFailure("Sign-in was declined.", "Show a new code");
                        // tvSignIn_declinedLead (Android 0548b9255, Apple 538e2e9a): a decline withdraws the code,
                        // so the scan-the-code lead would point at nothing. The next code restores it.
                        _codeDeclined = true;
                        UpdatePage();
                        return;
                    default:
                        ShowCodeFailure("Sign-in paused.", "Show a new code");
                        return;
                }
            }
        }
        catch (OperationCanceledException) when (pairing.IsCancellationRequested) { }
        catch (Exception ex)
        {
            Log.Info($"Phone sign-in failed type={ex.GetType().Name}");
            if (IsCurrent(pairing)) ShowCodeFailure(ticket is null ? "Couldn't get a sign-in code." : "Couldn't finish signing in on this Xbox.", "Try again");
        }
        finally
        {
            if (ReferenceEquals(_pairing, pairing)) _pairing = null;
            if (ticket is not null && !approved && pairing.IsCancellationRequested)
            {
                try { await client.DeviceLogin.CancelAsync(ticket); }
                catch (Exception ex) { Log.Info($"Cancel phone sign-in unavailable type={ex.GetType().Name}"); }
            }
        }
    }

    private void CompleteSignIn(SiloClient client, TokenPair tokens, string? profileId = null, string? profileToken = null, bool fromCode = false)
    {
        // Both completions run on the UI dispatcher. Only the first current-server success may save/route.
        if (!_active || _sessionAdopted || !ReferenceEquals(Session.Client, client)
#if DEBUG_SERVER
            || _preview is not null
#endif
            || _loginServer != client.Server || Servers.Active?.Url != ServerAddress.ToBaseUrl(client.Server)
            || Servers.RequiresHttpApproval(client.Server)) return;
        _sessionAdopted = true;
        try
        {
            client.SignIn(tokens, profileId, profileToken);
            // A saved account signing in again is refreshed; anyone else is saved as another account.
            Session.AdoptSignIn(client);
            AppSettings.RenewPlaybackLogin();
            Session.Persist();
        }
        catch (Exception ex)
        {
            _sessionAdopted = false;
            Log.Info($"Sign-in save failed type={ex.GetType().Name}");
            if (!fromCode) ShowPasswordError("Unable to save this session. Try again.");
            else ShowCodeFailure("Unable to save this session. Try again.", "Try again");
            return;
        }
        Log.Info("Sign-in session saved; applying profile launch policy");
        _loginLife?.Cancel();
        ShowCodeApproved(tokens.User?.Username);
        Session.ContinueToHome(Frame);
    }

    private bool IsCurrent(CancellationTokenSource pairing) => _active && ReferenceEquals(_pairing, pairing) && !pairing.IsCancellationRequested && !_sessionAdopted;
    private bool IsLoginCurrent(CancellationTokenSource lifetime) => _active && ReferenceEquals(_loginLife, lifetime) && !lifetime.IsCancellationRequested && !_sessionAdopted;

    /// <summary>The code page, around whatever its card is showing.</summary>
    private void ShowCodeScreen()
    {
        _keyboard.Hide();
        ServerPanel.Visibility = Visibility.Collapsed;
        CodePanel.Visibility = Visibility.Visible;
        PasswordPanel.Visibility = Visibility.Collapsed;
        UpdatePage();
        RestoreFocus();
    }

    /// <summary>The code card waits for a code. Neither sign-in page's own controls change.</summary>
    private void ResetCodeCard(Uri server)
    {
#if DEBUG_SERVER
        if (_preview is not null) _signInServer = new SignInServer(server, "Example server", null);
        else
#endif
        _signInServer = new SignInServer(server, AppSettings.GetServerName(ServerAddress.ToBaseUrl(server)), AppSettings.GetServerBranding(server));
        _activate = DeviceCodeFormat.ActivateText(ServerAddress.ToBaseUrl(server) + "/activate", string.Empty);
        _codeDeclined = false;
        CodeDetails.Visibility = Visibility.Visible;
        CodeIcon.Visibility = Visibility.Collapsed;
        QrImage.Source = null;
        QrFallback.Visibility = Visibility.Collapsed;
        CodeText.Text = ActivateText.Text = string.Empty;
        CodeLoadingRing.Visibility = PairingRing.Visibility = Visibility.Visible;
        CodeLoadingRing.IsActive = PairingRing.IsActive = true;
        PairingStatus.Text = "Getting a sign-in code…";
        var refocus = NewCodeButton.FocusState != FocusState.Unfocused;
        NewCodeButton.Visibility = Visibility.Collapsed;
        UpdatePage();
        if (refocus) FocusActions();
    }

#if DEBUG_SERVER
    private async Task ShowPreviewCodeAsync()
    {
        var ticket = new DeviceLoginTicket("preview", "K7Q2XMRT", "https://example.com/activate",
            "https://example.com/activate?code=K7Q2XMRT", DateTimeOffset.MaxValue, TimeSpan.FromSeconds(5));
        _activate = ActivateText.Text = ticket.ActivateText;
        UpdatePage();
        CodeText.Text = ticket.DisplayCode.Replace(' ', '\u2002');
        PairingStatus.Text = "Waiting for approval";
        CodeLoadingRing.IsActive = false;
        CodeLoadingRing.Visibility = Visibility.Collapsed;
        try { QrImage.Source = await QrImageAsync(ticket); }
        catch (Exception ex) { Log.Error("Preview QR", ex); }
    }

    internal void ShowPreview(ConnectionNavigation request)
    {
        StopConnectionWork();
        _preview = request.Preview;
        _expiredNotice = request.Screen == ConnectionScreen.Expired;
        _loginServer = new Uri(_preview.Servers.Active?.Url ?? "https://example.com");
        _options = new SignInOptions();
        _passwordOnly = false;
        SetPasswordBusy(false);
        _codeNotice = null;
        SetConnecting(false);
        if (request.Screen is ConnectionScreen.Server or ConnectionScreen.HttpWarning or ConnectionScreen.Discovery)
        {
            ShowServerEntry(request.Screen == ConnectionScreen.HttpWarning ? "http://192.0.2.10:8090" : null);
            if (request.Screen == ConnectionScreen.HttpWarning)
            {
                _pendingServer = new ServerSetupResult(new Uri("http://192.0.2.10:8090"));
                _pendingActivation = true;
                ShowHttpPrompt(_pendingServer.Server!);
            }
            if (request.Screen == ConnectionScreen.Discovery) ShowNearbyPreview();
        }
        else
        {
            ResetCodeCard(_loginServer);
            ShowCodeScreen();
            _ = ShowPreviewCodeAsync();
            if (request.Screen == ConnectionScreen.Password) ShowPasswordScreen();
        }
    }
#endif

    private void ShowHttpPrompt(Uri server, Button? opener = null)
    {
        _httpPromptOpener = opener;
        HttpPrompt.ShowHttp(server.Authority);
    }

    private void OnHttpDismissed()
    {
        _pendingServer = null;
        var opener = _httpPromptOpener;
        _httpPromptOpener = null;
        Log.Info("HTTP consent cancelled; credentials untouched");
        if (HttpPrompt.IsOpen || !_active) return;
        // TvServerSetupScreen.kt: Compose AlertDialog restores its opener. Never focus a field
        // on dismissal: the activating Enter/A KeyUp can otherwise open the Xbox keyboard.
        var panel = ServerPanel.Visibility == Visibility.Visible ? ServerPanel : CodePanel;
        FocusRetry.Until(panel, () =>
        {
            if (!_active || HttpPrompt.IsOpen || panel.Visibility != Visibility.Visible) return true;
            if (opener is not null && SettingsInput.IsWithin(opener, panel) && opener.Focus(FocusState.Programmatic)) return true;
            return PrimaryButton.Focus(FocusState.Programmatic);
        });
    }

    private Button PrimaryButton => ServerPanel.Visibility == Visibility.Visible ? ConnectButton
        : PasswordOpen ? SignInButton
        : NewCodeButton.Visibility == Visibility.Visible ? NewCodeButton
        : PasswordButton.Visibility == Visibility.Visible ? PasswordButton : ChangeServerButton;

    private void FocusActions() =>
        FocusRetry.Until(CodePanel, () => !_active || CodePanel.Visibility != Visibility.Visible || PrimaryButton.Focus(FocusState.Programmatic));

    public void RestoreFocus()
    {
        if (HttpPrompt.IsOpen || !_active) return;
#if DEBUG_SERVER
        if (ServerPanel.Visibility == Visibility.Visible && FocusRust()) return;
#endif
        if (ServerPanel.Visibility == Visibility.Visible)
            FocusRetry.Until(ServerPanel, () => !_active || HttpPrompt.IsOpen || ServerPanel.Visibility != Visibility.Visible || ServerBox.Focus(FocusState.Programmatic));
        else if (PasswordOpen)
            FocusRetry.Until(CodePanel, () => !_active || HttpPrompt.IsOpen || !PasswordOpen || UsernameBox.Focus(FocusState.Programmatic));
        else
            FocusActions();
    }

    public LeaveDialog LeavePrompt => LeavePromptHost;

    public bool OnBack()
    {
        if (LeavePromptHost.IsOpen) return true;
        if (_keyboard.IsVisible) { _keyboard.Hide(); return true; }
        if (HttpPrompt.Dismiss()) return true;
        if (CancelConnect()) return true;
        if (PasswordOpen && !_passwordOnly)
        {
            // The code stayed live beside the password form: the code page shows the same one.
            _passwordLife?.Cancel();
            ClearPassword();
            ClearPasswordError();
            ShowCodeScreen();
            return true;
        }
#if DEBUG_SERVER
        if (IsAuthPreview) return DebugServer.CloseAuthPreview(Frame);
#endif
        // TvAppNavigation.kt: Back from a sign-in started on Change Account or Settings › Accounts returns there.
        if (_fromAccounts && Frame.CanGoBack) Frame.GoBack();
        else if (ServerPanel.Visibility == Visibility.Visible && Frame.CanGoBack) Frame.GoBack();
        else LeavePromptHost.Show();
        return true;
    }

    private async void OnNewCodeClick(object sender, RoutedEventArgs args)
    {
        if (_loginServer is { } server && !_passwordBusy) await StartLoginAsync(server, stay: true);
    }

    private void OnChangeServerClick(object sender, RoutedEventArgs args)
    {
        StopConnectionWork();
        ForgetUnsignedServer();
        _expiredNotice = false;
        SetConnecting(false);
        ShowServerEntry(null);
    }

    /// <summary>
    /// Android 0a387afa0: Change server forgets a server this console never signed in to (no account saved on it),
    /// so the next launch opens setup instead of that server's sign-in code. A server with an account is kept; a
    /// failed write leaves it saved, as before.
    /// </summary>
    private void ForgetUnsignedServer()
    {
        try
        {
            if (_loginServer is { } server && Servers.Find(server) is { } saved && Servers.AccountsOn(saved.Id).Count == 0)
            {
                Servers.Remove(saved.Id);
                Log.Info("Change server: forgot a server without an account");
            }
        }
        catch (Exception ex) { Log.Error("Change server forget", ex); }
    }
}
