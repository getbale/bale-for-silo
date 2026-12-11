using Bale.Core.Auth;
using Bale.Core.Connection;
using Bale.Core.Layout;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.Storage.Streams;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Media.Imaging;

namespace Bale.Xbox;

public sealed partial class MainPage
{
    private SignInServer? _signInServer;
    private string _activate = string.Empty;
    private bool _codeDeclined;
    /// <summary>A line above the code page's title (why the password form closed).</summary>
    private string? _codeNotice;

    /// <summary>Everything on the sign-in pages that depends on the server, its sign-in options and which page shows.</summary>
    private void UpdatePage()
    {
        if (_signInServer is not { } server) return;
        var password = PasswordOpen;
        var column = SignInLayout.Xbox.ColumnWidth;

        SignInTitle.Text = $"Sign in to {server.Name}";
        SignInInstructions.Text = password
            ? _passwordOnly ? "This server only supports password sign-in." : "Enter your username and password, or scan the code with your phone."
            : _codeDeclined ? "Show a new code to try again." : $"Scan the code with your phone, or go to {_activate} and enter it.";
        PhoneHint.Visibility = password ? Visibility.Collapsed : Visibility.Visible;
        Balance(SignInInstructions, column);
        Balance(PhoneHint, column);

        // tv_signin_session_expired in strings.xml.
        var notice = _codeNotice ?? (_expiredNotice ? $"You were signed out of {server.Name}. Sign in again." : null);
        SessionNoticeText.Text = notice ?? string.Empty;
        SessionNotice.Visibility = notice is null ? Visibility.Collapsed : Visibility.Visible;
        ServerAddressText.Text = server.Address;
        SecurityNotice.Visibility = server.IsSecure ? Visibility.Collapsed : Visibility.Visible;
        Notices.Margin = new Thickness(0, 0, 0, notice is null && server.IsSecure ? 0 : LayoutV2.Tokens.GapSmall);

        ProviderHint.Text = _options.ProviderName is { } provider ? $"If you sign in with {provider}, use the code." : string.Empty;
        ProviderHint.Visibility = _options.ProviderName is null || _passwordOnly ? Visibility.Collapsed : Visibility.Visible;
        PasswordButton.Visibility = !password && _options.PasswordAvailable ? Visibility.Visible : Visibility.Collapsed;
        SignInButton.Visibility = password ? Visibility.Visible : Visibility.Collapsed;

        if (CodePanel.Visibility == Visibility.Visible)
        {
            PhoneCard.Visibility = Visibility.Collapsed;
            CodeCard.Visibility = Visibility.Visible;
            Card.Visibility = password && _passwordOnly ? Visibility.Collapsed : Visibility.Visible;
        }
        UpdateReady();
        UpdateBack();
    }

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
            if (_loginServer == server && CodePanel.Visibility == Visibility.Visible)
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

    private async Task ShowCodeAsync(DeviceLoginTicket ticket, CancellationTokenSource pairing, bool renewed)
    {
        _activate = ActivateText.Text = ticket.ActivateText;
        // TvMarqueeCodeTiles widens the grouping space to an en space; the underlying code is unchanged.
        CodeText.Text = ticket.DisplayCode.Replace(' ', '\u2002');
        UpdatePage();
        PairingStatus.Text = renewed ? "New code. Waiting for approval." : "Waiting for approval";
        QrImage.Source = null;
        try
        {
            var image = await QrImageAsync(ticket);
            if (IsCurrent(pairing))
            {
                QrImage.Source = image;
                QrFallback.Visibility = Visibility.Collapsed;
            }
        }
        catch (Exception ex)
        {
            Log.Error("Sign-in QR", ex);
            if (IsCurrent(pairing))
            {
                QrFallback.Visibility = Visibility.Visible;
            }
        }

        if (IsCurrent(pairing))
        {
            CodeLoadingRing.IsActive = false;
            CodeLoadingRing.Visibility = Visibility.Collapsed;
        }
    }

    private static async Task<BitmapImage> QrImageAsync(DeviceLoginTicket ticket)
    {
        // PngByteQRCode is managed byte-only rendering; BitmapImage decodes through UWP, not GDI+.
        var bytes = DeviceLoginQrCode.Png(ticket);
        using var stream = new InMemoryRandomAccessStream();
        using (var writer = new DataWriter(stream))
        {
            writer.WriteBytes(bytes);
            await writer.StoreAsync();
            writer.DetachStream();
        }
        stream.Seek(0);
        var image = new BitmapImage();
        await image.SetSourceAsync(stream);
        return image;
    }

    private void ShowCodeApproved(string? accountName)
    {
        // TvLoginScreen.kt CodeCard / strings.xml: withdraw the QR and confirm the saved account.
        ShowCodeIcon(LucidePaths.Check);
        PairingStatus.Text = string.IsNullOrWhiteSpace(accountName) ? "Signed in" : $"Signed in as {accountName}";
    }

    /// <summary>The card says what happened to its code in place of the code: it is no longer live, nor scannable.</summary>
    private void ShowCodeIcon(string icon)
    {
        QrImage.Source = null;
        CodeDetails.Visibility = Visibility.Collapsed;
        CodeIcon.Child = LucideIcon.Create(icon, SignInLayout.Xbox.CardIconSize);
        CodeIcon.Visibility = Visibility.Visible;
        CodeLoadingRing.IsActive = PairingRing.IsActive = false;
        CodeLoadingRing.Visibility = PairingRing.Visibility = Visibility.Collapsed;
    }

    private void ShowCodeFailure(string message, string action)
    {
        ShowCodeIcon(LucidePaths.Info);
        PairingStatus.Text = message;
        _newCode.Text = action;
        NewCodeButton.Visibility = Visibility.Visible;
        UpdatePage();
        // On the password page the viewer may be typing: only the card and the row of buttons change.
        if (!PasswordOpen)
            FocusRetry.Until(CodePanel, () => !_active || CodePanel.Visibility != Visibility.Visible || PasswordOpen || NewCodeButton.Focus(FocusState.Programmatic));
    }
}
