using Bale.Core.Settings;
using Bale.Core;
using Bale.Core.Auth;
using Bale.Core.Connection;
using Bale.Core.Native;
using Windows.UI.Core;

namespace Bale.Xbox.Services;

/// <summary>
/// The host's side of the app's session: the open client, and what the way between the pages asks for when somebody signs in, out
/// or over to another account (PagesWindow.Calls.cs). Rust has the session itself (<see cref="AppSession"/>) and that way. UI
/// thread only.
/// </summary>
internal static class Session
{
    private static CoreDispatcher? _dispatcher;
    private static bool _foreground = true;
    private static SiloClient? _client;
    private static ClosedViewer? _closed;
    private static CancellationTokenSource? _closedCheck;

    /// <summary>The profile that a switch has closed, and how it was shown.</summary>
    private sealed record ClosedViewer(SiloClient.ClosedProfile Profile, string? Name, Uri? Avatar);

    /// <summary>The pages from now on read with its login.</summary>
    public static SiloClient? Client
    {
        get => _client;
        private set
        {
            _client = value;
            PagesWindow.GiveSession(value);
        }
    }

    /// <summary>Shown on the top bar's profile button.</summary>
    public static string? ProfileName { get; private set; }

    /// <summary>The acting profile's picture, when it has one.</summary>
    public static Uri? ProfileAvatar { get; private set; }

    public static void Attach(CoreDispatcher dispatcher)
    {
        // The app can be launched again while it runs.
        if (_dispatcher is null) AppSession.Heard += LogNews;
        _dispatcher = dispatcher;
    }

    private static void LogNews(AppNews news)
    {
        if (news == AppNews.ServerVersion) Log.Info($"Server version {AppSession.ServerVersion ?? "unknown"}");
        else if (news == AppNews.Network) Log.Info("film network: another network");
    }

    /// <summary>MainTvActivity.kt looks for the server only while the app is in the foreground.</summary>
    public static void SetForeground(bool foreground)
    {
        if (_foreground == foreground) return;
        _foreground = foreground;
        if (!foreground) PagesWindow.Tell(WindowEvent.LeftForeground());
        AppSession.SetOnScreen(foreground);
    }

    /// <summary>
    /// The app works with this server from now on. The client is signed in when <see cref="AppSession"/> has prepared a saved
    /// login for it, and else waits for somebody to sign in.
    /// </summary>
    public static void Connect(Uri server)
    {
        // TvServerResolver.kt never lets stored credentials reach an unapproved HTTP origin.
        if (AppSettings.Servers.RequiresHttpApproval(server)) throw new InvalidOperationException("HTTP approval is required.");
        Disconnect();
        var client = new SiloClient(server, DeviceIdentity.Current(), onSessionExpired: RouteExpiryAsync,
            detailBackdropWidth: LayoutV2.LandingArtwork.Backdrop);
        try { client.BecomeOpen(); }
        catch
        {
            client.Dispose();
            throw;
        }
        Client = client;
    }

    /// <summary>Lets go of the client and of whoever acted. Nothing that it still hears is saved.</summary>
    private static SiloClient? LetGo()
    {
        ForgetClosedProfile();
        var old = Client;
        Client = null;
        ShowAs(null, null);
        return old;
    }

    private static void Disconnect() => LetGo()?.Dispose();

    public static void ActivateServer(Uri server, string? name = null, string? verifiedServerId = null)
    {
        var isOpen = AppSession.ActivateServer(server, name, verifiedServerId, ProfileName, ProfileAvatar);
        Disconnect();
        Log.Info($"Server selection committed; account open={isOpen}");
    }

    /// <summary>
    /// TvChangeAccountViewModel.kt activate: the open account changes (null: the server with no account, where a new
    /// sign-in starts). The departing account's session is saved first and the live client is dropped.
    /// </summary>
    public static void SwitchAccount(string serverId, string? accountId)
    {
        AppSession.SwitchAccount(serverId, accountId, ProfileName, ProfileAvatar);
        Disconnect();
        Log.Info($"Account switched; add={accountId is null}");
    }

    /// <summary>Remove Server signs out of every account on it, then forgets it (TvAccountsViewModel.kt onRemoveServer).</summary>
    public static bool RemoveServer(string id)
    {
        var left = AppSession.RemoveServer(id);
        EndOpenClientIfLeft(left);
        if (left.WasActive) Disconnect();
        Log.Info($"Saved server removed active={left.WasActive} accounts={left.Accounts}");
        _ = RevokeAsync(left);
        return left.WasActive;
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
        var left = AppSession.SignOutAccount(account.Id, removeServer);
        EndOpenClientIfLeft(left);
        Log.Info($"Account signed out open=false removeServer={removeServer}");
        await RevokeAsync(left);
    }

    private static void EndOpenClientIfLeft(LeftSession left)
    {
        if (left.EndsClient && LetGo() is { } client) _ = EndClientAsync(client);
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

    /// <summary>The sessions of the accounts that are gone, but for the open one's, whose client ends its own.</summary>
    private static async Task RevokeAsync(LeftSession left)
    {
        var unheard = await Task.Run(() => AppSession.Revoke(left));
        if (unheard > 0) Log.Info($"Background sign-out unavailable accounts={unheard}");
    }

    private static async Task RouteExpiryAsync(SiloClient client)
    {
        // TvAppNavigation.kt collects TokenManager.sessionExpired outside every page/route.
        // Await the root replacement so no failing request can publish a page error first.
        // Refresh runs off the UI thread.
        if (_dispatcher is not { } dispatcher) return;
        await dispatcher.RunAsync(CoreDispatcherPriority.High, () =>
        {
            try
            {
                if (!ReferenceEquals(Client, client) || !client.Expire()) return;
                // Expiry is not a sign-out (AccountEntry.kt needsSignIn): the account stays saved and asks to sign in again.
                ForgetClosedProfile();
                ShowAs(null, null);
                PagesWindow.Tell(WindowEvent.LoginOver());
            }
            catch (Exception ex)
            {
                Log.Error("Session expiry navigation", ex);
            }
        });
    }

    /// <summary>Goes on as a saved account, without making the TV wait for the server (MainTvActivity.kt).</summary>
    public static void Restore(AppOpening account)
    {
        Connect(account.Server!);
        ShowAs(account.ProfileName, account.ProfilePicture);
    }

    /// <summary>Saves the login and the profile of the moment for the open account, with the proof of the profile's PIN.</summary>
    public static void Persist() => AppSession.Persist(ProfileName, ProfileAvatar);

    /// <summary>The open account's profile count as last read, for Change Account and Settings › Accounts offline.</summary>
    public static void RecordProfileCount(SiloClient client, int count)
    {
        try
        {
            client.RecordProfileCount(count);
        }
        catch (Exception ex)
        {
            // A cached count is cosmetic; a failed write must not fail the picker or the menu.
            Log.Info($"Profile count save failed type={ex.GetType().Name}");
        }
    }

    // ---- The profile

    /// <summary>Local launch policy: the picker, even offline; only an explicit Yes opens Home. Null: the picker.</summary>
    public static string? AutomaticProfile => ProfileChoice.AutomaticId(AppSettings.ProfileId, StoredSettings.OpensLastProfile);

    /// <summary>The viewer chose this profile.</summary>
    /// <param name="proof">Of its PIN.</param>
    public static void OpenProfile(string id, string? proof, string? name, Uri? avatar)
    {
        Client!.UseProfile(id, proof);
        ShowAs(name, avatar);
        Persist();
    }

    /// <summary>
    /// AppRouter.swift switchProfile: temporarily closes the viewer, for <see cref="ReopenProfile"/>.
    /// </summary>
    /// <returns>Which profile it was; null when there was none.</returns>
    public static string? CloseProfile()
    {
        var closed = Client?.CloseProfileForSwitch();
        _closed = closed is null ? null : new(closed, ProfileName, ProfileAvatar);
        ClearProfile();
        return closed?.ProfileId;
    }

    /// <summary>Asks the server whether the closed profile may be opened again, and tells the window what it said.</summary>
    public static async Task CheckClosedProfileAsync()
    {
        using var check = new CancellationTokenSource();
        _closedCheck = check;
        var isValid = false;
        try
        {
            if (_closed is { } closed) isValid = await closed.Profile.VerifyAsync(check.Token) && !check.IsCancellationRequested;
        }
        catch (OperationCanceledException) when (check.IsCancellationRequested) { }
        catch (Exception ex)
        {
            Log.Info($"Switch Profile return failed type={ex.GetType().Name}");
        }
        if (ReferenceEquals(_closedCheck, check)) _closedCheck = null;
        if (!isValid) _closed = null;
        PagesWindow.Tell(WindowEvent.ClosedProfileChecked(isValid));
    }

    /// <summary>The closed profile acts again. False: the account or the choice is another one by now.</summary>
    public static bool ReopenProfile()
    {
        if (_closed is not { } closed || !closed.Profile.TryReopen()) return false;
        _closed = null;
        ShowAs(closed.Name, closed.Avatar);
        Persist();
        return true;
    }

    /// <summary>Nothing leads back to the closed profile.</summary>
    public static void ForgetClosedProfile()
    {
        _closed = null;
        _closedCheck?.Cancel();
    }

    /// <summary>
    /// Apple b5c73e3a (ContentView.swift siloProfileSelectionRequired): the active profile was deleted, so nobody acts any more.
    /// </summary>
    public static void LeaveProfile()
    {
        Log.Info("Active profile deleted: Who's watching");
        Client?.UseProfile(null);
        ClearProfile();
    }

    /// <summary>What the viewer changed of this profile, when it is the one that is open.</summary>
    public static void KeepSavedProfile(SiloClient client, string id, string? name, Uri? avatar)
    {
        if (client.ProfileId != id) return;
        ShowAs(name, avatar);
        Persist();
    }

    /// <summary>The viewer deleted this profile, perhaps the one that is open.</summary>
    public static void ForgetDeletedProfile(SiloClient client, string id)
    {
        if (client.ProfileId == id)
        {
            client.UseProfile(null);
            ShowAs(null, null);
        }
        AppSession.ForgetProfile(id);
        Persist();
    }

    /// <summary>Sign Out of the open account (TvSignOutDialog.kt): its server stays unless removed with it.</summary>
    public static async Task SignOutAsync(bool removeServer = false)
    {
        // What can't be saved throws, and leaves the old session usable.
        var left = AppSession.SignOut(removeServer);
        var client = LetGo();
        Log.Info($"Sign out committed removeServer={removeServer} accounts={left.Accounts}");
        if (client is not null) await EndClientAsync(client);
    }

    private static void ClearProfile()
    {
        AppSession.ClearProfile();
        ShowAs(null, null);
    }

    /// <summary>What the profile that is open is called, and its picture.</summary>
    private static void ShowAs(string? name, Uri? avatar)
    {
        ProfileName = name;
        ProfileAvatar = avatar;
    }
}
