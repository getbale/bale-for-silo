using Bale.Core.Settings;
using Bale.Core;
using Bale.Core.Auth;
using Bale.Core.Connection;
using Bale.Xbox.Views;
using Windows.UI.Core;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Navigation;

namespace Bale.Xbox.Services;

/// <summary>The one signed-in Silo session the app works with, shared by every page.</summary>
internal static class Session
{
    private static readonly object StateGate = new();
    private static Frame? _rootFrame;
    private static bool _routingExpiry;
    private static bool _foreground = true;
    private static string? _clientAccountId;
    private static ProfileSwitchReturn? _profileSwitchReturn;
    private static CancellationTokenSource? _profileReopen;

    private sealed record ProfileSwitchReturn(SiloClient.ClosedProfile Profile, PageStackEntry[] Journal,
        string? Name, Uri? Avatar);

    public static SiloClient? Client { get; private set; }

    public static ServerReachabilityMonitor? Reachability { get; private set; }

    /// <summary>Shown on the top bar's profile button.</summary>
    public static string? ProfileName { get; set; }

    /// <summary>The acting profile's picture, when it has one.</summary>
    public static Uri? ProfileAvatar { get; set; }

    /// <summary>The connected server's build identity (GET /api/v2/system/info), for logs and the debug readout only.</summary>
    public static string? ServerVersion { get; private set; }

    public static void Attach(Frame frame) => _rootFrame = frame;

    /// <summary>MainTvActivity.kt starts fresh discovery only while the app is in the foreground.</summary>
    public static void SetForeground(bool foreground)
    {
        if (_foreground == foreground) return;
        _foreground = foreground;
        if (foreground) Reachability?.StartForeground();
        else
        {
            ForgetProfileSwitchReturn();
            Reachability?.StopForeground();
        }
    }

    public static SiloClient Connect(Uri server)
    {
        lock (StateGate)
        {
            // TvServerResolver.kt never lets stored credentials reach an unapproved HTTP origin.
            if (AppSettings.Servers.RequiresHttpApproval(server)) throw new InvalidOperationException("HTTP approval is required.");
            Disconnect();
            var client = Client = new SiloClient(server, DeviceIdentity.Current(), onSessionExpired: RouteExpiryAsync,
                detailBackdropWidth: LayoutV2.LandingArtwork.Backdrop);
            // The account this client signs requests for; null while a new account signs in.
            _clientAccountId = AppSettings.Servers.ActiveAccount?.Id;
            Reachability = new ServerReachabilityMonitor(server);
            if (_foreground) Reachability.StartForeground();
            _routingExpiry = false;
            _ = ReadServerVersionAsync(server, client);
            client.TokensRefreshed += (_, _) =>
            {
                lock (StateGate)
                {
                    // A late refresh from the old server or account can never overwrite the new one's slot.
                    if (!ReferenceEquals(Client, client)) return;
                    try { Persist(); }
                    catch (Exception ex)
                    {
                        // The login is good all the same, and it is saved again with the next renewal or profile.
                        Log.Error("Renewed login not saved", ex);
                    }
                }
            };
            return client;
        }
    }

    private static async Task ReadServerVersionAsync(Uri server, SiloClient client)
    {
        try
        {
            using var probe = new ServerSetupProbe();
            var version = await probe.VersionAsync(server).ConfigureAwait(false);
            lock (StateGate)
            {
                if (!ReferenceEquals(Client, client)) return;
                ServerVersion = version;
            }
            Log.Info($"Server version {version ?? "unknown"}");
        }
        catch (Exception ex)
        {
            Log.Error("Server version", ex);
        }
    }

    private static void Disconnect()
    {
        ForgetProfileSwitchReturn();
        ServerVersion = null;
        Reachability?.Dispose();
        Reachability = null;
        var old = Client;
        Client = null;
        _clientAccountId = null;
        old?.Dispose();
        ProfileName = null;
        ProfileAvatar = null;
    }

    public static void ActivateServer(Uri server, string? name = null, string? verifiedServerId = null)
    {
        lock (StateGate)
        {
            Persist();
            AppSettings.Servers.AddAndActivate(server, name, verifiedServerId);
            Disconnect();
            Log.Info($"Server selection committed; account open={AppSettings.Servers.ActiveAccount is not null}");
        }
    }

    /// <summary>
    /// TvChangeAccountViewModel.kt activate: the open account changes (null: the server with no account, where a new
    /// sign-in starts). The departing account's session is saved first and the live client is dropped.
    /// </summary>
    public static void SwitchAccount(string serverId, string? accountId)
    {
        lock (StateGate)
        {
            Persist();
            AppSettings.Servers.ActivateAccount(serverId, accountId);
            Disconnect();
            Log.Info($"Account switched; add={accountId is null}");
        }
    }

    /// <summary>
    /// A sign-in on the active server succeeded: save it as a new account, or refresh the saved account it matches
    /// (multi-account spec §5). Call after <see cref="SiloClient.SignIn"/> and before <see cref="Persist"/>.
    /// </summary>
    public static SavedAccount AdoptSignIn(SiloClient client)
    {
        lock (StateGate)
        {
            if (!ReferenceEquals(Client, client)) throw new InvalidOperationException("The sign-in client is no longer current.");
            var account = AppSettings.Servers.AdoptSignIn(client.Account?.Id, client.Account?.Username);
            _clientAccountId = account.Id;
            return account;
        }
    }

    /// <summary>Remove Server signs out of every account on it, then forgets it (TvAccountsViewModel.kt onRemoveServer).</summary>
    public static bool RemoveServer(string id)
    {
        List<(Uri Server, string Refresh, string? Access)> revoke;
        bool wasActive;
        lock (StateGate)
        {
            var entry = AppSettings.Servers.Snapshot.Entries.First(s => s.Id == id);
            wasActive = AppSettings.Servers.Active?.Id == id;
            revoke = Revocations(entry, AppSettings.Servers.AccountsOn(id));
            // Persist the removal before destroying credentials; a failed local write leaves the sessions usable.
            var removed = AppSettings.Servers.Remove(id);
            EndOpenClientIfRemoved(removed);
            if (wasActive) Disconnect();
            foreach (var account in removed) StoredSignIns.Forget(account);
            Log.Info($"Saved server removed active={wasActive} accounts={removed.Count}");
        }
        _ = RevokeAsync(revoke);
        return wasActive;
    }

    /// <summary>
    /// Settings › Accounts Sign Out of an account that is not open: it leaves this device (its server stays unless
    /// <paramref name="removeServer"/>), and its session ends on the server in the background, best effort.
    /// </summary>
    public static async Task SignOutAccountAsync(SavedAccount account, bool removeServer = false)
    {
        if (AppSettings.Servers.ActiveAccount?.Id == account.Id)
        {
            await SignOutAsync(removeServer);
            return;
        }
        List<(Uri Server, string Refresh, string? Access)> revoke;
        lock (StateGate)
        {
            var entry = AppSettings.Servers.Snapshot.Entries.First(s => s.Id == account.ServerId);
            revoke = Revocations(entry, (SavedAccount[])[account]);
            var removed = AppSettings.Servers.RemoveAccount(account.Id, removeServer);
            EndOpenClientIfRemoved(removed);
            foreach (var gone in removed) StoredSignIns.Forget(gone);
            Log.Info($"Account signed out open=false removeServer={removeServer}");
        }
        await RevokeAsync(revoke);
    }

    /// <summary>The saved sessions to end on the server; the open account's live client ends its own.</summary>
    private static List<(Uri Server, string Refresh, string? Access)> Revocations(SavedServer server, IReadOnlyList<SavedAccount> accounts)
    {
        var list = new List<(Uri, string, string?)>();
        foreach (var account in accounts)
        {
            if (account.Id == _clientAccountId || account.NeedsSignIn) continue;
            if (StoredSignIns.RefreshToken(account) is { } refresh) list.Add((new Uri(server.Url), refresh, StoredSignIns.AccessToken(account)));
        }
        return list;
    }

    /// <summary>After a durable removal: the open account's client, if removed, ends its session and is dropped.</summary>
    private static void EndOpenClientIfRemoved(IReadOnlyList<SavedAccount> removed)
    {
        if (Client is not { } client || !removed.Any(a => a.Id == _clientAccountId)) return;
        ForgetProfileSwitchReturn();
        Reachability?.Dispose();
        Reachability = null;
        Client = null; // Detached first, so no late refresh writes it back.
        _clientAccountId = null;
        ProfileName = null;
        ProfileAvatar = null;
        _ = EndClientAsync(client);
    }

    private static async Task EndClientAsync(SiloClient client)
    {
        try
        {
            await client.SignOutAsync();
        }
        finally
        {
            client.Dispose();
        }
    }

    private static async Task RevokeAsync(List<(Uri Server, string Refresh, string? Access)> sessions)
    {
        foreach (var (server, refresh, access) in sessions)
        {
            // Never send a removed account's credentials to an HTTP origin the viewer has not approved.
            if (AppSettings.Servers.RequiresHttpApproval(server)) continue;
            try
            {
                using var client = new SiloClient(server, DeviceIdentity.Current());
                client.RestoreSession(refresh, access);
                await client.SignOutAsync();
            }
            catch (Exception ex)
            {
                Log.Info($"Background sign-out unavailable type={ex.GetType().Name}");
            }
        }
    }

    private static async Task RouteExpiryAsync(SiloClient client)
    {
        // TvAppNavigation.kt collects TokenManager.sessionExpired outside every page/route.
        // Await the root replacement so no failing request can publish a page error first.
        // Refresh runs off the UI thread: use the attached frame, never Window.Current there.
        if (_rootFrame is not { } frame) return;
        await frame.Dispatcher.RunAsync(CoreDispatcherPriority.High, () =>
        {
            try
            {
                if (ReferenceEquals(Client, client) && !client.IsSignedIn)
                {
                    Expire();
                }
            }
            catch (Exception ex)
            {
                Log.Error("Session expiry navigation", ex);
            }
        });
    }

    /// <summary>Restores the open account's credentials locally, without making the TV wait for a refresh (MainTvActivity.kt).</summary>
    public static void Restore(Uri server, SavedAccount account, string refreshToken)
    {
        var id = ProfileChoice.AutomaticId(account.ProfileId, StoredSettings.OpensLastProfile);
        Connect(server).RestoreSession(refreshToken, StoredSignIns.AccessToken(account), account.AccessTokenExpiresAt,
            id, id is null ? null : StoredSignIns.ProfileProof(account));
        ProfileName = id is null ? null : account.ProfileName;
        ProfileAvatar = id is not null && Uri.TryCreate(account.ProfileAvatar, UriKind.Absolute, out var avatar) ? avatar : null;
    }

    /// <summary>Saves resumable credentials to the open account's slot, including PIN proof for an automatic profile.</summary>
    public static void Persist()
    {
        lock (StateGate)
        {
            if (Client is not { RefreshToken: { } refreshToken } client) return;
            if (AppSettings.Servers.Active?.Url != ServerAddress.ToBaseUrl(client.Server)) return;
            if (AppSettings.Servers.ActiveAccount is not { } account || account.Id != _clientAccountId) return;
            _routingExpiry = false;
            StoredSignIns.KeepRefreshToken(account, refreshToken);
            StoredSignIns.KeepAccessToken(account, client.AccessToken);
            StoredSignIns.KeepProfileProof(account, client.ProfileToken);
            AppSettings.Servers.UpdateActiveAccount(a => a with
            {
                AccessTokenExpiresAt = client.AccessTokenExpiresAt,
                // The picker has no acting profile; switching there must retain the last saved pick.
                ProfileId = client.ProfileId ?? a.ProfileId,
                ProfileName = client.ProfileId is null ? a.ProfileName : ProfileName,
                ProfileAvatar = client.ProfileId is null ? a.ProfileAvatar : ProfileAvatar?.AbsoluteUri,
                Username = client.Account?.Username ?? a.Username,
                // The first verified /me fills the id a migrated account never stored (AccountEntry.kt).
                ServerUserId = a.ServerUserId ?? client.Account?.Id,
                NeedsSignIn = false,
            });
        }
    }

    /// <summary>The open account's profile count as last read, for Change Account and Settings › Accounts offline.</summary>
    public static void RecordProfileCount(SiloClient client, int count)
    {
        lock (StateGate)
        {
            if (!ReferenceEquals(Client, client) || AppSettings.Servers.ActiveAccount is not { } account
                || account.Id != _clientAccountId || account.ProfileCount == count) return;
            try
            {
                AppSettings.Servers.UpdateActiveAccount(a => a with { ProfileCount = count });
            }
            catch (Exception ex)
            {
                // A cached count is cosmetic; a failed write must not fail the picker or the menu.
                Log.Info($"Profile count save failed type={ex.GetType().Name}");
            }
        }
    }

    /// <summary>Local launch policy: default to the picker, even offline; only an explicit Yes opens Home.</summary>
    /// <param name="choose">An account was just chosen on Change Account: its picker waits for a choice.</param>
    public static void ContinueToHome(Frame frame, bool choose = false)
    {
        ForgetProfileSwitchReturn();
        var client = Client!;
        var id = choose ? null : ProfileChoice.AutomaticId(AppSettings.ProfileId, StoredSettings.OpensLastProfile);
        if (id is null)
        {
            client.UseProfile(null);
            frame.Navigate(typeof(RustAppPage), RustAppEntry.Profiles(client));
        }
        else
        {
            // Preserve a restored protected profile's proof (ProfileLaunchPreferences.kt Automatic).
            if (client.ProfileId != id)
            {
                client.UseProfile(id);
            }

            frame.Navigate(typeof(ShellPage));
        }

        frame.BackStack.Clear();
    }

    /// <summary>AppRouter.swift switchProfile: temporarily close the viewer and remember where Back should return.</summary>
    /// <param name="frame">The root frame hosting the switch action.</param>
    /// <param name="add">Open the new-profile form once the picker loads (the profile menu's Add Profile).</param>
    public static void SwitchProfile(Frame frame, bool add = false)
    {
        ForgetProfileSwitchReturn();
        var name = ProfileName;
        var avatar = ProfileAvatar;
        var closed = Client?.CloseProfileForSwitch();
        ShowProfilePicker(frame, closed, name, avatar, add);
    }

    private static void ShowProfilePicker(Frame frame, SiloClient.ClosedProfile? closed = null,
        string? name = null, Uri? avatar = null, bool add = false)
    {
        ClearProfile();
        if (Client is not { } client || !frame.Navigate(typeof(RustAppPage), RustAppEntry.Profiles(client, add, closed?.ProfileId))) return;
        // Keep the picker a root. Only cancellation may put the old journal back, after the same viewer is open.
        if (closed is not null && frame.BackStack.Count > 0)
            _profileSwitchReturn = new(closed, frame.BackStack.ToArray(), name, avatar);
        frame.BackStack.Clear();
    }

    /// <summary>What the pages were opened with that Back from Who's watching puts back.</summary>
    internal static object?[] ProfileSwitchEntries =>
        _profileSwitchReturn is { } saved ? Array.ConvertAll(saved.Journal, page => page.Parameter) : [];

    public static void ForgetProfileSwitchReturn()
    {
        _profileSwitchReturn = null;
        _profileReopen?.Cancel();
    }

    public static bool TryCancelProfileSwitch(Frame frame)
    {
        if (_profileReopen is not null) return true;
        if (_profileSwitchReturn is not { } saved || Client is not { } client) return false;
        _profileSwitchReturn = null;
        _ = ReopenProfileAsync(frame, saved, client);
        return true;
    }

    private static async Task ReopenProfileAsync(Frame frame, ProfileSwitchReturn saved, SiloClient client)
    {
        using var reopen = new CancellationTokenSource();
        _profileReopen = reopen;
        var opened = false;
        try
        {
            if (!await saved.Profile.VerifyAsync(reopen.Token) || reopen.IsCancellationRequested
                || frame.Content is not RustAppPage { ShowsProfiles: true } || !ReferenceEquals(Client, client) || !saved.Profile.TryReopen()) return;
            opened = true;
            ProfileName = saved.Name;
            ProfileAvatar = saved.Avatar;
            Persist();
            foreach (var entry in saved.Journal) frame.BackStack.Add(entry);
            frame.GoBack();
            if (frame.Content is RustAppPage { ShowsProfiles: true }) throw new InvalidOperationException("Profile return navigation did not complete.");
            frame.ForwardStack.Clear();
        }
        catch (OperationCanceledException) when (reopen.IsCancellationRequested) { }
        catch (Exception ex)
        {
            // AppRouter.swift cancelProfileSwitch: the picker stays, and the next Back leaves it.
            Log.Info($"Switch Profile return failed type={ex.GetType().Name}");
            if (opened && frame.Content is RustAppPage { ShowsProfiles: true } && ReferenceEquals(Client, client))
            {
                frame.BackStack.Clear();
                client.UseProfile(null);
                ClearProfile();
            }
        }
        finally
        {
            _profileReopen = null;
            if (frame.Content is RustAppPage { ShowsProfiles: true } picker) picker.TellStays();
        }
    }

    /// <summary>
    /// Apple b5c73e3a (ContentView.swift siloProfileSelectionRequired): the active profile was deleted, so Who's
    /// watching replaces the shell, as Switch Profile does. Bale's picker never opens a lone profile by itself, so it
    /// stays up even with one profile left. A late answer for a profile no longer active changes nothing. UI thread.
    /// </summary>
    public static bool ReturnToProfilePicker(SiloClient client, string profileId)
    {
        if (!ReferenceEquals(Client, client) || client.ProfileId != profileId || _rootFrame is not { } frame) return false;
        Log.Info("Active profile deleted: Who's watching");
        ForgetProfileSwitchReturn();
        client.UseProfile(null);
        ShowProfilePicker(frame);
        return true;
    }

    /// <summary>
    /// TvAppNavigation.kt: a rejected refresh on any route keeps the server, never a dead Back entry. Expiry is not a
    /// sign-out (AccountEntry.kt needsSignIn): the account stays saved and asks to sign in again.
    /// </summary>
    private static void Expire()
    {
        if (_routingExpiry || Client is not { } client || _rootFrame is not { } frame)
        {
            return;
        }

        _routingExpiry = true;
        ForgetProfileSwitchReturn();
        if (AppSettings.Servers.ActiveAccount is { } account && account.Id == _clientAccountId)
        {
            AppSettings.Servers.MarkNeedsSignIn(account.Id);
            // The server refused these credentials; keep the account, not its dead tokens.
            StoredSignIns.Forget(account);
        }
        client.ForgetSession();
        ProfileName = null;
        ProfileAvatar = null;
        // TvAppNavigation.kt sessionExpired: Login on the same server with the explanatory notice.
        StartPage.OpenExpired(frame);
    }

    /// <summary>Sign Out of the open account (TvSignOutDialog.kt): its server stays unless removed with it.</summary>
    public static async Task SignOutAsync(bool removeServer = false)
    {
        SiloClient? client;
        lock (StateGate)
        {
            var entry = AppSettings.Servers.Active;
            var account = AppSettings.Servers.ActiveAccount;
            // TvServerResolver.kt: durable removal first. Failure leaves the old session usable.
            IReadOnlyList<SavedAccount> removed = account is not null ? AppSettings.Servers.RemoveAccount(account.Id, removeServer)
                : removeServer && entry is not null ? AppSettings.Servers.Remove(entry.Id) : [];
            Reachability?.Dispose();
            Reachability = null;
            ForgetProfileSwitchReturn();
            client = Client;
            Client = null; // A late refresh must not write a signed-out session back to the vault.
            _clientAccountId = null;
            foreach (var gone in removed) StoredSignIns.Forget(gone);
            ProfileName = null;
            ProfileAvatar = null;
            Log.Info($"Sign out committed removeServer={removeServer} accounts={removed.Count}");
        }
        if (client is not null)
        {
            try
            {
                await client.SignOutAsync();
            }
            finally
            {
                client.Dispose();
            }
        }
    }

    private static void ClearProfile()
    {
        if (Client is not null && AppSettings.Servers.ActiveAccount is { } account && account.Id == _clientAccountId)
            StoredSignIns.KeepProfileProof(account, null);
        AppSettings.ProfileId = null;
        AppSettings.ProfileName = null;
        AppSettings.ProfileAvatar = null;
        ProfileName = null;
        ProfileAvatar = null;
    }
}
