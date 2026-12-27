using System.Globalization;
using System.Text.Json;
using Bale.Core;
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
    private CancellationTokenSource? _countsRead;

    private static byte[] AttachSaved(SavedServerRegistry servers, bool canGoBack) => AppPage.Attach(current: true, badges: null, Array.Empty<string>(),
        accentText: 0, accent: 0, NumberFormatInfo.CurrentInfo, DateOnly.FromDateTime(DateTime.Today), audiobooks: false, saved: servers.Snapshot,
        canGoBack: canGoBack);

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
        if (_rust is not null && !_wasLeft && _entry is { Servers: { } servers } entry) entry.Page.TellSaved(servers.Snapshot);
    });

    private void OnAccountsRequest(RustAppEntry entry, JsonElement request)
    {
        if (_wasLeft || entry.Servers is not { } servers) return;
        switch (request.GetProperty("request").GetString())
        {
            case "open_account":
                OpenAccount(entry, servers, Text(request, "account")!);
                break;
            case "add_account":
                SignIn(entry, servers, Text(request, "server")!, account: null);
                break;
            case "sign_in_again":
                var account = Text(request, "account")!;
                SignIn(entry, servers, ServerOf(servers, account), account);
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
            case "read_profile_counts":
                _ = ReadProfileCountsAsync(entry, servers);
                break;
            case "notice":
                ShowNotice(Text(request, "text")!);
                break;
            case "leave_app":
#if DEBUG_SERVER
                if (entry.IsPreview && DebugServer.CloseAuthPreview(Frame)) break;
#endif
                AskToLeave();
                break;
        }
    }

    private static string? ServerOf(SavedServerRegistry servers, string account) =>
        servers.Snapshot.Accounts.FirstOrDefault(saved => saved.Id == account)?.ServerId;

    /// <summary>Opens a saved account, whose picker waits for a choice.</summary>
    private void OpenAccount(RustAppEntry entry, SavedServerRegistry servers, string account)
    {
        var isOpen = servers.ActiveAccount?.Id == account;
        if (!entry.IsPreview && isOpen && Session.Client is not null)
        {
            // AppRouter+Accounts.swift showCurrentAccountPicker: the picker that opened this page is still there.
            if (Frame.CanGoBack && Frame.BackStack[^1].Parameter is RustAppEntry { Kind: RustAppEntry.ProfilesKind })
            {
                Frame.GoBack();
                Frame.ForwardStack.Clear();
            }
            else Session.SwitchProfile(Frame);
            return;
        }
        if (!SwitchTo(entry, servers, ServerOf(servers, account), account)) return;
        if (entry.IsPreview)
        {
            entry.Page.TellAccountsChanged(servers.Snapshot, isDone: true);
            return;
        }
        // Everything behind belonged to the old account.
        if (MainPage.TryOpenSaved(Frame, choose: true)) return;
        Frame.Navigate(typeof(MainPage), MainPage.AccountChosen);
        Frame.BackStack.Clear();
    }

    /// <summary>Makes this account the open one of its server, or none of them. False: the page has been told that it failed.</summary>
    private static bool SwitchTo(RustAppEntry entry, SavedServerRegistry servers, string? server, string? account)
    {
        // On Change account the open one stays open, also when its login is over.
        if (entry.Kind == RustAppEntry.ChangeAccountKind && account is not null && servers.ActiveAccount?.Id == account) return true;
        try
        {
            server = server ?? throw new InvalidOperationException("The account is gone.");
            if (entry.IsPreview) servers.ActivateAccount(server, account);
            else Session.SwitchAccount(server, account);
            return true;
        }
        catch (Exception error)
        {
            Log.Info($"Account change failed type={error.GetType().Name}");
            entry.Page.TellAccountsChanged(servers.Snapshot, isDone: false);
            return false;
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
            // Change account's preview opens every saved account the same way.
            if (entry.Kind == RustAppEntry.ChangeAccountKind && account is not null) OpenAccount(entry, servers, account);
            else Frame.Navigate(typeof(MainPage), new ConnectionNavigation(preview, ConnectionScreen.Login));
            return;
        }
#endif
        if (!SwitchTo(entry, servers, server, account)) return;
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

    // ---- Change account

    /// <summary>
    /// TvChangeAccountViewModel.kt init: reads every account's profiles once, each with its own login. A server that can't be
    /// reached or refuses the login keeps the last count: nobody is signed out or asked for anything. <see cref="OnSavedChanged"/>
    /// brings the new ones to the page.
    /// </summary>
    private async Task ReadProfileCountsAsync(RustAppEntry entry, SavedServerRegistry servers)
    {
        using var read = new CancellationTokenSource();
        _countsRead = read;
        try
        {
            var refresher = new AccountProfilesRefresher(servers, ProfileCountsOf(entry, servers));
            var changed = await Task.Run(() => refresher.RefreshAllAsync(read.Token));
            Log.Info($"Account profile counts refreshed changed={changed.Count}");
        }
        catch (Exception error)
        {
            Log.Info($"Account profile refresh failed type={error.GetType().Name}");
        }
        finally
        {
            if (ReferenceEquals(_countsRead, read)) _countsRead = null;
        }
    }

    private static AccountProfileCountSource ProfileCountsOf(RustAppEntry entry, SavedServerRegistry servers)
    {
#if DEBUG_SERVER
        if (entry.Preview is { } preview) return preview.ProfileCounts;
#endif
        var identity = DeviceIdentity.Current();
        return AccountProfilesRefresher.FromSavedSessions(servers, VaultAccountCredentials.Instance, url => new SiloClient(url, identity));
    }

    /// <summary>Back from Change account when there is a page behind it, or when it couldn't open.</summary>
    private void LeaveChangeAccount(RustAppEntry entry)
    {
#if DEBUG_SERVER
        if (entry.IsPreview && DebugServer.CloseAuthPreview(Frame)) return;
#endif
        if (Frame.CanGoBack) Frame.GoBack();
        else AskToLeave();
    }
}
