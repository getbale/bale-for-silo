using Bale.Core.Settings;
using Bale.Core;
using Bale.Core.Auth;
using Bale.Core.Connection;
using Bale.Xbox.Views;
using Windows.UI.Core;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Navigation;

namespace Bale.Xbox.Services;

/// <summary>
/// The pages' side of the app's session: the open client, and the way between the pages when somebody signs in, out or over to
/// another account. Rust has the session itself (<see cref="AppSession"/>). UI thread only.
/// </summary>
internal static class Session
{
    private static Frame? _rootFrame;
    private static bool _foreground = true;
    private static ProfileSwitchReturn? _profileSwitchReturn;
    private static CancellationTokenSource? _profileReopen;

    private sealed record ProfileSwitchReturn(SiloClient.ClosedProfile Profile, PageStackEntry[] Journal,
        string? Name, Uri? Avatar);

    public static SiloClient? Client { get; private set; }

    /// <summary>Shown on the top bar's profile button.</summary>
    public static string? ProfileName { get; set; }

    /// <summary>The acting profile's picture, when it has one.</summary>
    public static Uri? ProfileAvatar { get; set; }

    public static void Attach(Frame frame)
    {
        // The app can be launched again while it runs.
        if (_rootFrame is null) AppSession.Heard += LogNews;
        _rootFrame = frame;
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
        if (!foreground) ForgetProfileSwitchReturn();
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
        ForgetProfileSwitchReturn();
        var old = Client;
        Client = null;
        ProfileName = null;
        ProfileAvatar = null;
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
        // Refresh runs off the UI thread: use the attached frame, never Window.Current there.
        if (_rootFrame is not { } frame) return;
        await frame.Dispatcher.RunAsync(CoreDispatcherPriority.High, () =>
        {
            try
            {
                if (ReferenceEquals(Client, client) && client.Expire()) ShowExpired(frame);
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
        ProfileName = account.ProfileName;
        ProfileAvatar = account.ProfilePicture;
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
    private static void ShowExpired(Frame frame)
    {
        ForgetProfileSwitchReturn();
        ProfileName = null;
        ProfileAvatar = null;
        // TvAppNavigation.kt sessionExpired: Login on the same server with the explanatory notice.
        StartPage.OpenExpired(frame);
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
        ProfileName = null;
        ProfileAvatar = null;
    }
}
