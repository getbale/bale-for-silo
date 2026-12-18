using Bale.Core.Auth;
using Bale.Core.Connection;
using Bale.Core.Settings;
using Bale.Xbox.Services;
using Windows.UI.Xaml;

namespace Bale.Xbox;

public sealed partial class MainPage
{
    private SignInServer? _signInServer;
    private string _activate = string.Empty;
    private bool _codeDeclined;
    /// <summary>A line above the code page's title (why the password form closed).</summary>
    private string? _codeNotice;

    // The code card (ui-pages.md B.2 item 9; TvLoginScreen.kt CodeCard): the QR or its wait or its fallback, the code and
    // where to enter it; or, once the code is gone, an icon in their place; and the pairing line with its wait mark.
    private string? _qrSvg;
    private bool _qrWaiting;
    private bool _qrFallback;
    private string _codeText = string.Empty;
    private string _activateText = string.Empty;
    /// <summary>check or info: the code is gone, the icon says what happened to it.</summary>
    private string? _codeIcon;
    private string _pairingStatus = string.Empty;
    private bool _pairingBusy;

    /// <summary>Everything on the sign-in pages that depends on the server, its sign-in options and which page shows.</summary>
    private void UpdatePage()
    {
        if (_signInServer is null) return;
        // An error that hid the provider hint lasts until the page changes again.
        _providerHintHidden = false;
        UpdateReady();
        UpdateBack();
    }

    /// <summary>The code page's lines for the server: its title, how to sign in, the notices.</summary>
    private string SignInTitle => $"Sign in to {_signInServer?.Name}";

    private string SignInInstructions => PasswordOpen
        ? _passwordOnly ? "This server only supports password sign-in." : "Enter your username and password, or scan the code with your phone."
        : _codeDeclined ? "Show a new code to try again." : $"Scan the code with your phone, or go to {_activate} and enter it.";

    // tv_signin_session_expired in strings.xml.
    private string? SessionNotice => _codeNotice ?? (_expiredNotice ? $"You were signed out of {_signInServer?.Name}. Sign in again." : null);

    private string? ProviderHint => _options.ProviderName is { } provider && !_passwordOnly && !_providerHintHidden
        ? $"If you sign in with {provider}, use the code." : null;

    private bool PasswordButtonShown => !PasswordOpen && _options.PasswordAvailable;

    /// <summary>The code card shows beside both pages, but for a server that only takes passwords.</summary>
    private bool CodeCardShown => _screen != SignInScreen.Server && !(PasswordOpen && _passwordOnly);

    private async Task RefreshServerBrandingAsync(Uri server, CancellationTokenSource pairing)
    {
        try
        {
            var branding = await ServerBranding.FetchAsync(server, pairing.Token);
            if (branding is null || !IsLoginCurrent(pairing)) return;
#if DEBUG_SERVER
            if (_preview is null) AppSettings.SetServerBranding(ServerAddress.ToBaseUrl(server), branding);
#else
            AppSettings.SetServerBranding(ServerAddress.ToBaseUrl(server), branding);
#endif
            if (_loginServer == server && _screen != SignInScreen.Server)
            {
                _signInServer = new SignInServer(server, branding.ServerName, branding);
                UpdatePage();
            }
        }
        catch (OperationCanceledException) when (pairing.IsCancellationRequested)
        {
        }
        catch (Exception ex)
        {
            // SignInServer.kt treats optional branding as a fallback, never a sign-in failure.
            Log.Info($"Sign-in branding unavailable type={ex.GetType().Name}");
        }
    }

    private Task ShowCodeAsync(DeviceLoginTicket ticket, CancellationTokenSource pairing, bool renewed)
    {
        _activate = _activateText = ticket.ActivateText;
        // TvMarqueeCodeTiles widens the grouping space to an en space; the underlying code is unchanged.
        _codeText = ticket.DisplayCode.Replace(' ', ' ');
        UpdatePage();
        _pairingStatus = renewed ? "New code. Waiting for approval." : "Waiting for approval";
        _qrSvg = null;
        try
        {
            var svg = QrSvg(ticket);
            if (IsCurrent(pairing))
            {
                _qrSvg = svg;
                _qrFallback = false;
            }
        }
        catch (Exception ex)
        {
            Log.Error("Sign-in QR", ex);
            if (IsCurrent(pairing)) _qrFallback = true;
        }

        if (IsCurrent(pairing)) _qrWaiting = false;
        SyncRust();
        return Task.CompletedTask;
    }

    /// <summary>The official TvLoginViewModel.kt's QR content (DeviceLoginQrCode.Content) as SVG, which Rust draws.</summary>
    private static string QrSvg(DeviceLoginTicket ticket) => AboutLinks.QrSvg(DeviceLoginQrCode.Content(ticket));

    private void ShowCodeApproved(string? accountName)
    {
        // TvLoginScreen.kt CodeCard / strings.xml: withdraw the QR and confirm the saved account.
        ShowCodeIcon("check");
        _pairingStatus = string.IsNullOrWhiteSpace(accountName) ? "Signed in" : $"Signed in as {accountName}";
        SyncRust();
    }

    /// <summary>The card says what happened to its code in place of the code: it is no longer live, nor scannable.</summary>
    private void ShowCodeIcon(string icon)
    {
        _qrSvg = null;
        _codeIcon = icon;
        _qrWaiting = _pairingBusy = false;
        SyncRust();
    }

    private void ShowCodeFailure(string message, string action)
    {
        ShowCodeIcon("info");
        _pairingStatus = message;
        _newCodeText = action;
        _newCodeShown = true;
        UpdatePage();
        // On the password page the viewer may be typing: only the card and the row of buttons change.
        if (!PasswordOpen) FocusTarget(SignInTarget.NewCode);
    }
}
