using Bale.Core.Connection;
using Bale.Core.Layout;
using Bale.Xbox.Services;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Automation;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Controls.Primitives;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox;

public sealed partial class MainPage
{
    private CancellationTokenSource? _probeLife;
    private ServerSetupScheme _scheme;
    private ServerSetupResult? _pendingServer;
    private string? _pendingName;
    private bool _pendingActivation;
    private LanServerDiscovery? _discovery;
    private IReadOnlyList<DiscoveredServer> _nearby = [];

    private void ShowServerEntry(string? server, string? error = null, bool discover = true)
    {
        _keyboard.Hide();
        ServerPanel.Visibility = PhoneCard.Visibility = Card.Visibility = Visibility.Visible;
        CodePanel.Visibility = PasswordPanel.Visibility = CodeCard.Visibility = Visibility.Collapsed;
        ServerBox.Text = server ?? string.Empty;
        ServerError.Text = error ?? string.Empty;
        ServerError.Visibility = error is null ? Visibility.Collapsed : Visibility.Visible;
        SetConnecting(false);
        Balance(ServerLead, SignInLayout.Xbox.ColumnWidth);
        Balance(PhoneText, SignInLayout.Xbox.CardWidth - 2 * LayoutV2.Tokens.GapLarge);
        UpdateBack();
#if DEBUG_SERVER
        if (discover && _preview is null)
#else
        if (discover)
#endif
        {
            _discovery ??= new LanServerDiscovery(Dispatcher, UpdateNearby);
            _discovery.Start();
        }
        RestoreFocus();
    }

    private void StopDiscovery()
    {
        _discovery?.Dispose();
        _discovery = null;
    }

    private void OnServerTextChanged(object sender, TextChangedEventArgs args)
    {
        if (ServerError is null || ServerSecurityHint is null || PortBox is null) return;
        ServerError.Visibility = Visibility.Collapsed;
        ServerSecurityHint.Visibility = ServerSetupAddress.UsesCleartext(ServerBox.Text, _scheme, PortBox.Text)
            ? Visibility.Visible : Visibility.Collapsed;
#if DEBUG_SERVER
        SyncRust();
#endif
    }

    private void OnAdvancedClick(object sender, RoutedEventArgs args)
    {
        if (_connecting) return;
        var visible = AdvancedPanel.Visibility != Visibility.Visible;
        AdvancedPanel.Visibility = visible ? Visibility.Visible : Visibility.Collapsed;
#if DEBUG_SERVER
        SyncRust();
#endif
    }

    private void OnSchemeClick(object sender, RoutedEventArgs args)
    {
        if (!_connecting && sender is ToggleButton { Tag: string value } && Enum.TryParse<ServerSetupScheme>(value, out var scheme)) _scheme = scheme;
        AutoButton.IsChecked = _scheme == ServerSetupScheme.Auto;
        HttpsButton.IsChecked = _scheme == ServerSetupScheme.Https;
        HttpButton.IsChecked = _scheme == ServerSetupScheme.Http;
        OnServerTextChanged(this, null!);
    }

    private void SetConnecting(bool connecting)
    {
        _connecting = connecting;
        ServerBox.IsReadOnly = PortBox.IsReadOnly = connecting;
        // Apple 2d7a4011: while a connect runs, Back stops it (CancelConnect).
        _connect.Text = connecting ? "Connecting…" : "Connect";
        UpdateReady();
    }

    /// <summary>Stops a running connect quietly: no error, no HTTP question, no further address (Apple 2d7a4011).</summary>
    private bool CancelConnect()
    {
        if (!_connecting || ServerPanel.Visibility != Visibility.Visible || _probeLife is not { } probe) return false;
        Log.Info("Server setup: connect cancelled");
        probe.Cancel();
        SetConnecting(false);
        ConnectButton.Focus(FocusState.Programmatic);
        return true;
    }

    private async void OnConnectClick(object sender, RoutedEventArgs args)
    {
        if (_connecting || HttpPrompt.IsOpen) return;
        _keyboard.Hide();
        try { await ProbeServerAsync(ServerSetupAddress.Candidates(ServerBox.Text, _scheme, PortBox.Text), ConnectButton); }
        catch (ArgumentException ex)
        {
            ServerError.Text = ex.Message;
            ServerError.Visibility = Visibility.Visible;
            if (ex is ServerAddressException { PortField: true })
            {
                // Apple d1837b92: only the Port field's own value points at Port, with Advanced open so it is in view.
                if (AdvancedPanel.Visibility != Visibility.Visible) OnAdvancedClick(this, null!);
                FocusRetry.Until(ServerPanel, () => !_active || ServerPanel.Visibility != Visibility.Visible || PortBox.Focus(FocusState.Programmatic));
            }
            else RestoreFocus();
        }
    }

    private async Task ProbeServerAsync(IReadOnlyList<Uri> candidates, Button opener)
    {
        _probeLife?.Cancel();
        _probeLife?.Dispose();
        var lifetime = _probeLife = new CancellationTokenSource();
        SetConnecting(true);
        try
        {
            ServerSetupResult result;
            string? name;
#if DEBUG_SERVER
            if (_preview is not null)
            {
                result = new ServerSetupResult(candidates[0]);
                name = "Example server";
            }
            else
#endif
            {
                using var probe = new ServerSetupProbe(log: message => Log.Info(message));
                result = await probe.ProbeAsync(candidates, lifetime.Token);
                name = result.Server is { } found ? await probe.NameAsync(found, lifetime.Token) : null;
            }
            if (!_active || lifetime.IsCancellationRequested || !ReferenceEquals(_probeLife, lifetime)) return;
            _pendingName = name;
            SetConnecting(false);
            if (result.Server is not { } server)
            {
                ShowSetupError(result.Error ?? ServerSetupProbe.NetworkError);
                return;
            }
            if (result.NeedsSetup)
            {
                // First-admin account creation is a separate flow, not a password-login fallback.
                ShowSetupError("This server has no accounts yet. Set it up on your phone or in a browser, then try again.");
                return;
            }
            _pendingActivation = true;
            _pendingServer = result;
            if (Servers.RequiresHttpApproval(server))
            {
                _keyboard.Hide();
                Log.Info("HTTP setup gate awaiting exact-origin consent");
                ShowHttpPrompt(server, opener);
                return;
            }
            await FinishServerSelectionAsync(result);
        }
        catch (OperationCanceledException) when (lifetime.IsCancellationRequested) { }
        catch (Exception ex)
        {
            Log.Info($"Server setup failed type={ex.GetType().Name}");
            if (_active && !lifetime.IsCancellationRequested) ShowSetupError("Unable to save the server. Please try again.");
        }
        finally
        {
            if (ReferenceEquals(_probeLife, lifetime)) SetConnecting(false);
        }
    }

    private async void OnHttpConfirmed()
    {
        _httpPromptOpener = null;
        if (!_active || _pendingServer is not { Server: { } server } result) return;
        _pendingServer = null;
        try
        {
            Servers.ApproveHttp(server);
#if DEBUG_SERVER
            Log.Info($"HTTP exact-origin consent saved preview={_preview is not null}");
#else
            Log.Info("HTTP exact-origin consent saved");
#endif
            if (_pendingActivation) await FinishServerSelectionAsync(result);
            else await ResolveServerAsync(server);
        }
        catch (Exception ex)
        {
            Log.Info($"HTTP consent or selection failed type={ex.GetType().Name}");
            ShowSetupError("Unable to save the server. Please try again.");
        }
    }

    private async Task FinishServerSelectionAsync(ServerSetupResult result)
    {
        _pendingServer = null;
        if (result.Server is not { } server || !_active) return;
#if DEBUG_SERVER
        if (_preview is not null)
        {
            Servers.AddAndActivate(server, _pendingName, result.VerifiedServerId);
            _loginServer = server;
            await StartLoginAsync(server);
            return;
        }
#endif
        Session.ActivateServer(server, _pendingName, result.VerifiedServerId);
        _expiredNotice = false;
        Frame.BackStack.Clear(); // Old server pages must never be reachable after committing a selection.
        await ResolveServerAsync(server);
    }

    private void ShowSetupError(string error)
    {
        ServerError.Text = error;
        ServerError.Visibility = Visibility.Visible;
        SetConnecting(false);
        ConnectButton.Focus(FocusState.Programmatic);
    }

    private void UpdateNearby(IReadOnlyList<DiscoveredServer> servers)
    {
        if (!_active || ServerPanel.Visibility != Visibility.Visible) return;
        var focus = FocusManager.GetFocusedElement();
        var focusedId = ReferenceEquals(focus, NearbyFirst) ? _nearby.ElementAtOrDefault(0)?.ServerId
            : ReferenceEquals(focus, NearbySecond) ? _nearby.ElementAtOrDefault(1)?.ServerId : null;
        _nearby = servers.Take(2).ToArray();
        NearbyPanel.Visibility = _nearby.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
        NearbySecond.Visibility = _nearby.Count > 1 ? Visibility.Visible : Visibility.Collapsed;
        for (var i = 0; i < _nearby.Count; i++)
        {
            _nearbyNames[i].Text = _nearby[i].Name;
            _nearbyAddresses[i].Text = _nearby[i].Server.Authority;
            AutomationProperties.SetName(i == 0 ? NearbyFirst : NearbySecond, $"{_nearby[i].Name}, {_nearby[i].Server.Authority}");
        }
        if (focusedId is not null && !HttpPrompt.IsOpen)
        {
            var index = Array.FindIndex(_nearby.ToArray(), row => row.ServerId == focusedId);
            (index == 0 ? NearbyFirst : index == 1 ? NearbySecond : ConnectButton).Focus(FocusState.Programmatic);
        }
#if DEBUG_SERVER
        SyncRust();
#endif
    }

    private async void OnNearbyClick(object sender, RoutedEventArgs args)
    {
        if (_connecting || HttpPrompt.IsOpen) return;
        var index = ReferenceEquals(sender, NearbySecond) ? 1 : 0;
        if (_nearby.ElementAtOrDefault(index) is not { } row) return;
        ServerBox.Text = ServerAddress.ToBaseUrl(row.Server);
        await ProbeServerAsync((Uri[])[row.Server], index == 1 ? NearbySecond : NearbyFirst); // Still run the contract/setup and HTTP gates before saving anything.
    }

    private void ShowNearbyPreview() => UpdateNearby((DiscoveredServer[])[
        new DiscoveredServer("preview-first", "Living room", new Uri("http://192.0.2.10:8090")),
        new DiscoveredServer("preview-second", "Media room", new Uri("http://192.0.2.11:8090")),
    ]);
}
