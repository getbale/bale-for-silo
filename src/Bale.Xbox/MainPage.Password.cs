using Bale.Core.Auth;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Automation;
using Windows.UI.Xaml.Controls;

namespace Bale.Xbox;

public sealed partial class MainPage
{
    private SignInOptions _options = new();
    private bool _passwordOnly;
    private bool _passwordBusy;
    /// <summary>Cancels only the password request: the code beside the form stays live.</summary>
    private CancellationTokenSource? _passwordLife;
    /// <summary>Completes once a password request has ended, whatever came of it.</summary>
    private TaskCompletionSource? _passwordFlight;

    private void OnPasswordClick(object sender, RoutedEventArgs args)
    {
        if (_options.PasswordAvailable && !_passwordBusy) ShowPasswordScreen();
    }

    /// <summary>The password form, with the code still live in the card beside it.</summary>
    private void ShowPasswordScreen(bool keepFocus = false)
    {
        if (!keepFocus) _keyboard.Hide();
        _codeNotice = null;
        ServerPanel.Visibility = Visibility.Collapsed;
        CodePanel.Visibility = PasswordPanel.Visibility = Visibility.Visible;
        // Sign in again: the saved account's username is filled in (TvAccountsViewModel.kt onSignInAgain).
#if DEBUG_SERVER
        if (_preview is null && string.IsNullOrEmpty(UsernameBox.Text) && Servers.ActiveAccount?.Username is { } username)
#else
        if (string.IsNullOrEmpty(UsernameBox.Text) && Servers.ActiveAccount?.Username is { } username)
#endif
            UsernameBox.Text = username;
        UpdatePage();
        if (!keepFocus) RestoreFocus();
    }

    private void ClearPassword()
    {
        PasswordInput.Password = string.Empty;
        PasswordInput.PasswordRevealMode = PasswordRevealMode.Hidden;
        AutomationProperties.SetName(RevealButton, "Show password");
        _reveal.Icon = LucidePaths.Eye;
    }

    private void OnRevealClick(object sender, RoutedEventArgs args)
    {
        if (_passwordBusy) return;
        var reveal = PasswordInput.PasswordRevealMode != PasswordRevealMode.Visible;
        PasswordInput.PasswordRevealMode = reveal ? PasswordRevealMode.Visible : PasswordRevealMode.Hidden;
        AutomationProperties.SetName(RevealButton, reveal ? "Hide password" : "Show password");
        _reveal.Icon = reveal ? LucidePaths.EyeOff : LucidePaths.Eye;
    }

    private void OnUsernameChanged(object sender, TextChangedEventArgs args) => ClearPasswordError();
    private void OnPasswordChanged(object sender, RoutedEventArgs args) => ClearPasswordError();
    private void ClearPasswordError()
    {
        if (PasswordError is not null) PasswordError.Visibility = Visibility.Collapsed;
    }

    private void SetPasswordBusy(bool busy)
    {
        _passwordBusy = busy;
        UsernameBox.IsEnabled = PasswordInput.IsEnabled = RevealButton.IsEnabled = !busy;
        // Sign in keeps its focus while it works; its click does nothing until then.
        SignInButton.IsEnabled = _options.PasswordAvailable;
        _signIn.Text = busy ? "Signing in…" : "Sign in";
        UpdateReady();
    }

    private async void OnSignInClick(object sender, RoutedEventArgs args)
    {
        if (_passwordBusy || !_options.PasswordAvailable || _loginServer is not { } server) return;
        _keyboard.Hide();
        if (AuthInputRules.ValidationError(UsernameBox.Text, PasswordInput.Password) is { } error)
        {
            ShowPasswordError(error);
            return;
        }
#if DEBUG_SERVER
        if (_preview is not null)
        {
            // Preview input exercises the real blank/error/focus rules, never a password POST or vault write.
            ShowPasswordError("Incorrect username or password.");
            return;
        }
#endif
        if (_loginLife is not { } lifetime || !IsLoginCurrent(lifetime) || Servers.RequiresHttpApproval(server)) return;
        SetPasswordBusy(true);
        // The fields are about to be disabled: an Enter from one must not drop focus to wherever XAML picks.
        SignInButton.Focus(FocusState.Programmatic);
        using var attempt = CancellationTokenSource.CreateLinkedTokenSource(lifetime.Token);
        _passwordLife = attempt;
        var flight = _passwordFlight = new TaskCompletionSource();
        bool Current() => IsLoginCurrent(lifetime) && !attempt.IsCancellationRequested;
        try
        {
            using var flow = new PasswordSignIn(server, DeviceIdentity.Current());
            var result = await flow.SubmitAsync(UsernameBox.Text, PasswordInput.Password, _options, attempt.Token);
            if (!Current()) return;
            Log.Info($"Password sign-in completed accepted={result.Tokens is not null} passwordDisabled={result.PasswordTurnedOff}");
            SetPasswordBusy(false);
            if (result.Tokens is { } tokens && Session.Client is { } client) CompleteSignIn(client, tokens);
            else if (result.PasswordTurnedOff)
            {
                _options = _options with { PasswordAvailable = false };
                if (!_passwordOnly)
                {
                    // Back to the code, which never stopped waiting, and say why.
                    ClearPassword();
                    _codeNotice = result.Error;
                    ShowCodeScreen();
                }
                else
                {
                    // No usable credential path: retain Change server rather than submitting again.
                    ShowPasswordError(result.Error!);
                    SignInButton.IsEnabled = false;
                    ChangeServerButton.Focus(FocusState.Programmatic);
                }
            }
            else ShowPasswordError(result.Error ?? "Login failed");
        }
        catch (OperationCanceledException) when (attempt.IsCancellationRequested) { }
        catch (Exception ex)
        {
            Log.Info($"Password sign-in failed type={ex.GetType().Name}");
            if (Current()) ShowPasswordError("Network error. Check your connection.");
        }
        finally
        {
            if (ReferenceEquals(_passwordLife, attempt)) _passwordLife = null;
            if (ReferenceEquals(_passwordFlight, flight))
            {
                _passwordFlight = null;
                if (ReferenceEquals(_loginLife, lifetime)) SetPasswordBusy(false);
            }
            flight.TrySetResult();
        }
    }

    private void ShowPasswordError(string message)
    {
        PasswordError.Text = message;
        PasswordError.Visibility = Visibility.Visible;
        var usernameMissing = message == "Username is required";
        var field = usernameMissing ? (Control)UsernameBox : PasswordInput;
        if (message.StartsWith("Incorrect username or password.", StringComparison.Ordinal)) ProviderHint.Visibility = Visibility.Collapsed;
        FocusRetry.Until(CodePanel, () => !_active || !PasswordOpen || field.Focus(FocusState.Programmatic));
    }
}
