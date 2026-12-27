using Bale.Core;
using Bale.Core.Native;
using Bale.Core.Profiles;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Bale.Xbox.Views;

namespace Bale.Xbox;

/// <summary>What Settings and the pages of the profiles both ask for: the account's name, signing out, and the way back.</summary>
public sealed partial class RustAppPage
{
    // Made when first opened.
    private SignOutDialog? _signOut;
    private bool _signingOut;
    private CancellationTokenSource? _accountRead;

    /// <summary>The page that this one was opened from; for the pages of the profiles Who's watching when there is none.</summary>
    private void GoBack(RustAppEntry entry)
    {
        if (_wasLeft) return;
#if DEBUG_SERVER
        DebugNavigationHistory.Shared.Add("back", RustUi.DescribeApp());
#endif
        if (entry.Kind == RustAppEntry.AccountsKind) LeaveAccounts(entry);
        else if (entry.Servers is not null) LeaveChangeAccount(entry);
        else if (Frame.CanGoBack) Frame.GoBack();
        else if (entry is { HasOwnBar: true, IsPreview: false } && entry.IsCurrent(Session.Client)
            && Frame.Navigate(typeof(RustAppPage), RustAppEntry.Profiles(entry.Client))) Frame.BackStack.Clear();
    }

    private void ShowSignOut()
    {
        if (_signOut is null)
        {
            _signOut = new SignOutDialog();
            _signOut.SignOutRequested += OnSignOutRequested;
            _signOut.Dismissed += RestoreFocus;
            Root.Children.Add(_signOut);
        }
        _signOut.Show();
    }

    private async void OnSignOutRequested(bool removeServer)
    {
        if (_signingOut || _entry is not { } entry || !entry.IsCurrent(Session.Client)) return;
        _signingOut = true;
        entry.Page.Tell("signing_out");
        await Session.SignOutAsync(removeServer);
        if (!ReferenceEquals(Frame?.Content, this) || Session.Client is not null) return;
        // TvAppNavigation.kt: a kept server asks to sign in, a removed one leads to the next one that is left.
        if (MainPage.TryOpenSaved(Frame)) return;
        Frame.Navigate(typeof(MainPage));
        Frame.BackStack.Clear();
    }

    private async Task ReadAccountAsync(RustAppEntry entry)
    {
        using var read = new CancellationTokenSource();
        _accountRead = read;
        try
        {
            var account = await entry.Client.GetAccountAsync(read.Token);
            if (read.IsCancellationRequested || !entry.IsCurrent(Session.Client)) return;
            AppSettings.AccountName = account?.Username;
            entry.Page.TellAccount(account?.Username);
        }
        catch (OperationCanceledException) when (read.IsCancellationRequested) { }
        // The page stays without the account's name, such as when there is no connection.
        catch (Exception error) when (error is not ApiException { ResponseStatusCode: 401 }) { Log.Error("Account name", error); }
        catch (ApiException) { }
        finally { if (ReferenceEquals(_accountRead, read)) _accountRead = null; }
    }
}
