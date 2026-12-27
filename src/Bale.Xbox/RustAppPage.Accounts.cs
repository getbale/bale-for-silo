using System.Globalization;
using System.Text.Json;
using Bale.Core.Connection;
using Bale.Core.Native;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.UI.Core;

namespace Bale.Xbox;

/// <summary>
/// What a page about the servers and accounts on this Xbox asks for (host.rs's <c>Request</c>): another account, a sign-out, a
/// server that goes. The list, the logins and the session are the app's; the page gets the list and every change of it.
/// </summary>
public sealed partial class RustAppPage
{
    private SavedServerRegistry? _followed;

    private static byte[] AttachSaved(SavedServerRegistry servers) => AppPage.Attach(current: true, badges: null, ratings: [], accentText: 0, accent: 0,
        NumberFormatInfo.CurrentInfo, DateOnly.FromDateTime(DateTime.Today), audiobooks: false, saved: servers.Snapshot);

    /// <summary>Until the page leaves the screen it hears of every change.</summary>
    private void FollowSaved(RustAppEntry entry)
    {
        _followed = entry.Servers;
        if (_followed is not null) _followed.Changed += OnSavedChanged;
    }

    private void LeaveSaved()
    {
        if (_followed is not null) _followed.Changed -= OnSavedChanged;
        _followed = null;
    }

    private void OnSavedChanged() => _ = Dispatcher.RunAsync(CoreDispatcherPriority.Normal, () =>
    {
        if (_rust is not null && _entry is { Servers: { } servers } entry) entry.Page.TellSaved(servers.Snapshot);
    });

    private void OnAccountsRequest(RustAppEntry entry, JsonElement request)
    {
        if (_wasLeft || entry.Servers is not { } servers) return;
        switch (request.GetProperty("request").GetString())
        {
            case "add_account":
                SignIn(entry, servers, Text(request, "server")!, account: null);
                break;
            case "sign_in_again":
                var account = Text(request, "account")!;
                SignIn(entry, servers, servers.Snapshot.Accounts.FirstOrDefault(saved => saved.Id == account)?.ServerId, account);
                break;
            case "sign_out_account":
                _ = SignOutAccountAsync(entry, servers, Text(request, "account")!, request.GetProperty("removes_server").GetBoolean());
                break;
            case "remove_server":
                RemoveServer(entry, servers, Text(request, "server")!);
                break;
            // What is open stays open until the new server has answered and, for HTTP, the viewer has agreed.
            case "add_server":
#if DEBUG_SERVER
                if (entry.Preview is { } preview)
                {
                    Frame.Navigate(typeof(MainPage), new ConnectionNavigation(preview));
                    break;
                }
#endif
                Frame.Navigate(typeof(MainPage), MainPage.ServerEntry);
                break;
        }
    }

    /// <summary>
    /// Opens the server with this account, or with none for a new one, and the sign-in there. The pages behind belonged to the
    /// old account.
    /// </summary>
    private void SignIn(RustAppEntry entry, SavedServerRegistry servers, string? server, string? account)
    {
#if DEBUG_SERVER
        if (entry.Preview is { } preview)
        {
            Frame.Navigate(typeof(MainPage), new ConnectionNavigation(preview, ConnectionScreen.Login));
            return;
        }
#endif
        try
        {
            Session.SwitchAccount(server ?? throw new InvalidOperationException("The account is gone."), account);
        }
        catch (Exception error)
        {
            Log.Info($"Account change failed type={error.GetType().Name}");
            entry.Page.TellAccountsChanged(servers.Snapshot, isDone: false);
            return;
        }
        Frame.BackStack.Clear();
        Frame.Navigate(typeof(MainPage), MainPage.AccountSignIn);
    }

    private async Task SignOutAccountAsync(RustAppEntry entry, SavedServerRegistry servers, string id, bool removeServer)
    {
        var isDone = false;
        try
        {
            if (entry.IsPreview) servers.RemoveAccount(id, removeServer);
            else
            {
                var wasOpen = servers.ActiveAccount?.Id == id;
                await Session.SignOutAccountAsync(servers.Snapshot.Accounts.First(saved => saved.Id == id), removeServer);
                if (_wasLeft) return;
                if (wasOpen)
                {
                    OpenNext();
                    return;
                }
            }
            isDone = true;
        }
        catch (Exception error)
        {
            Log.Info($"Account sign-out failed type={error.GetType().Name}");
        }
        if (!_wasLeft) entry.Page.TellAccountsChanged(servers.Snapshot, isDone);
    }

    private void RemoveServer(RustAppEntry entry, SavedServerRegistry servers, string id)
    {
        var isDone = false;
        try
        {
            if (entry.IsPreview) servers.Remove(id);
            else if (Session.RemoveServer(id))
            {
                OpenNext();
                return;
            }
            isDone = true;
        }
        catch (Exception error)
        {
            Log.Info($"Saved server removal failed type={error.GetType().Name}");
        }
        entry.Page.TellAccountsChanged(servers.Snapshot, isDone);
    }

    /// <summary>What the accounts that are left lead to. No page of the old one can be reached any more.</summary>
    private void OpenNext()
    {
        Frame.Navigate(typeof(MainPage));
        Frame.BackStack.Clear();
    }

    /// <summary>
    /// Back from Accounts. A change there that left no profile open leads to what opens next, not to the old pages
    /// (TvAppNavigation.kt).
    /// </summary>
    private void LeaveAccounts(RustAppEntry entry)
    {
#if DEBUG_SERVER
        if (entry.IsPreview && DebugServer.CloseAuthPreview(Frame)) return;
#endif
        if (Frame.CanGoBack && Session.Client is not null) Frame.GoBack();
        else OpenNext();
    }
}
