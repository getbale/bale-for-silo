using Bale.Core.Auth;
using Bale.Xbox.Services;
using Windows.UI.Xaml;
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

    private void OnPasswordClick()
    {
        if (_options.PasswordAvailable && !_passwordBusy) ShowPasswordScreen();
    }

    /// <summary>The password form, with the code still live in the card beside it.</summary>
    private void ShowPasswordScreen(bool keepFocus = false)
    {
        if (!keepFocus) _keyboard.Hide();
        _codeNotice = null;
        _screen = SignInScreen.Password;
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
        SyncRust();
    }

    private void OnRevealClick()
    {
        if (_passwordBusy) return;
        var reveal = PasswordInput.PasswordRevealMode != PasswordRevealMode.Visible;
        PasswordInput.PasswordRevealMode = reveal ? PasswordRevealMode.Visible : PasswordRevealMode.Hidden;
        SyncRust();
    }

    private void OnUsernameChanged(object sender, TextChangedEventArgs args) => ClearPasswordError();
    private void OnPasswordChanged(object sender, RoutedEventArgs args) => ClearPasswordError();
    private void ClearPasswordError()
    {
        if (_passwordError is null) return;
        _passwordError = null;
        SyncRust();
    }

    private void SetPasswordBusy(bool busy)
    {
        _passwordBusy = busy;
        UsernameBox.IsEnabled = PasswordInput.IsEnabled = !busy;
        // Sign in keeps its focus while it works; its click does nothing until then.
        _signInBlocked = !_options.PasswordAvailable;
        UpdateReady();
    }

    private async void OnSignInClick()
    {
        if (_passwordBusy || _signInBlocked || !_options.PasswordAvailable || _loginServer is not { } server) return;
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
        FocusTarget(SignInTarget.SignIn);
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
                    _signInBlocked = true;
                    FocusTarget(SignInTarget.ChangeServer);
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
        _passwordError = message;
        var usernameMissing = message == "Username is required";
        if (message.StartsWith("Incorrect username or password.", StringComparison.Ordinal)) _providerHintHidden = true;
        SyncRust();
        FocusTarget(usernameMissing ? SignInTarget.Username : SignInTarget.Password);
    }
}
