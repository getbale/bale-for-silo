using Bale.Core.Connection;
using Bale.Xbox.Services;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;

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
        _screen = SignInScreen.Server;
        ServerBox.Text = server ?? string.Empty;
        _serverError = error;
        SetConnecting(false);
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
        if (ServerBox is null || PortBox is null) return;
        _serverError = null;
        _cleartext = ServerSetupAddress.UsesCleartext(ServerBox.Text, _scheme, PortBox.Text);
        UpdateReady();
    }

    private void OnAdvancedClick()
    {
        if (_connecting) return;
        _advanced = !_advanced;
        SyncRust();
    }

    private void OnSchemeClick(ServerSetupScheme scheme)
    {
        if (!_connecting) _scheme = scheme;
        OnServerTextChanged(this, null!);
    }

    private void SetConnecting(bool connecting)
    {
        _connecting = connecting;
        ServerBox.IsReadOnly = PortBox.IsReadOnly = connecting;
        // Apple 2d7a4011: while a connect runs, Back stops it (CancelConnect).
        UpdateReady();
    }

    /// <summary>Stops a running connect quietly: no error, no HTTP question, no further address (Apple 2d7a4011).</summary>
    private bool CancelConnect()
    {
        if (!_connecting || _screen != SignInScreen.Server || _probeLife is not { } probe) return false;
        Log.Info("Server setup: connect cancelled");
        probe.Cancel();
        SetConnecting(false);
        FocusTarget(SignInTarget.Connect);
        return true;
    }

    private async void OnConnectClick()
    {
        if (_connecting || _connectBlocked || HttpPrompt.IsOpen) return;
        _keyboard.Hide();
        try { await ProbeServerAsync(ServerSetupAddress.Candidates(ServerBox.Text, _scheme, PortBox.Text), SignInTarget.Connect); }
        catch (ArgumentException ex)
        {
            _serverError = ex.Message;
            SyncRust();
            if (ex is ServerAddressException { PortField: true })
            {
                // Apple d1837b92: only the Port field's own value points at Port, with Advanced open so it is in view.
                if (!_advanced) OnAdvancedClick();
                FocusTarget(SignInTarget.Port);
            }
            else RestoreFocus();
        }
    }

    private async Task ProbeServerAsync(IReadOnlyList<Uri> candidates, SignInTarget opener)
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
        _serverError = error;
        SetConnecting(false);
        FocusTarget(SignInTarget.Connect);
    }

    private void UpdateNearby(IReadOnlyList<DiscoveredServer> servers)
    {
        if (!_active || _screen != SignInScreen.Server) return;
        var focused = Host.FocusState != FocusState.Unfocused;
        var focusedId = !focused ? null
            : _lastFocus == SignInTarget.Nearby0 ? _nearby.ElementAtOrDefault(0)?.ServerId
            : _lastFocus == SignInTarget.Nearby1 ? _nearby.ElementAtOrDefault(1)?.ServerId : null;
        _nearby = servers.Take(2).ToArray();
        SyncRust();
        if (focusedId is not null && !HttpPrompt.IsOpen)
        {
            var index = Array.FindIndex(_nearby.ToArray(), row => row.ServerId == focusedId);
            FocusTarget(index == 0 ? SignInTarget.Nearby0 : index == 1 ? SignInTarget.Nearby1 : SignInTarget.Connect);
        }
    }

    private async void OnNearbyClick(int index)
    {
        if (_connecting || HttpPrompt.IsOpen) return;
        if (_nearby.ElementAtOrDefault(index) is not { } row) return;
        ServerBox.Text = ServerAddress.ToBaseUrl(row.Server);
        await ProbeServerAsync((Uri[])[row.Server], index == 1 ? SignInTarget.Nearby1 : SignInTarget.Nearby0); // Still run the contract/setup and HTTP gates before saving anything.
    }

    private void ShowNearbyPreview() => UpdateNearby((DiscoveredServer[])[
        new DiscoveredServer("preview-first", "Living room", new Uri("http://192.0.2.10:8090")),
        new DiscoveredServer("preview-second", "Media room", new Uri("http://192.0.2.11:8090")),
    ]);
}
