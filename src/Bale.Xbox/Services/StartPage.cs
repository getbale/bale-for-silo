using Bale.Core.Connection;
using Bale.Core.Native;
using Bale.Core.Settings;
using Bale.Xbox.Views;
using Windows.UI.Xaml.Controls;

namespace Bale.Xbox.Services;

/// <summary>
/// The page that the servers and accounts on this Xbox lead to: at the app's start, and whenever the open account is another
/// one. Sign-in shows only when it has something to ask: an address, consent for HTTP, or a login.
/// </summary>
internal static class StartPage
{
    private static bool _launchResolved;

    /// <summary>Opens it. No page behind it can be reached any more.</summary>
    /// <param name="choose">An account was just chosen on Change account: its picker waits for a choice.</param>
    internal static void Open(Frame frame, bool choose = false)
    {
        SignInReason reason;
        try
        {
            var launch = !_launchResolved;
            _launchResolved = true;
            // TvAppNavigation.kt start destination with multi-account spec §4.2: Every Time at a cold launch with two or more
            // saved accounts starts at Change account; so does no open account while another has a session.
            var route = AppSettings.Servers.Route(selectionRequired: launch && !StoredSettings.OpensLastProfile, StoredSignIns.HasSession);
            Log.Info($"Connection route={route} launch={launch}");
            if (route == AccountRoute.ChangeAccount)
            {
                Show(frame, RustAppEntry.ChangeAccount());
                return;
            }
            var server = route == AccountRoute.ServerEntry || !ServerAddress.TryParse(AppSettings.ServerUrl ?? string.Empty, out var open) ? null : open;
            if (server is not null && TryRestore(frame, server, choose)) return;
            reason = server is null ? SignInReason.Address : SignInReason.Login;
        }
        catch (Exception ex)
        {
            // A list that can't be read must not be replaced with an empty one, nor the logins in the vault be lost with it.
            Log.Info($"Connection startup blocked type={ex.GetType().Name}");
            reason = SignInReason.UnreadableList;
        }
        Show(frame, RustAppEntry.SignIn(reason, choose));
    }

    /// <summary>The server ended the open account's login (TvAppNavigation.kt sessionExpired).</summary>
    internal static void OpenExpired(Frame frame) => Show(frame, RustAppEntry.SignIn(SignInReason.Expired));

    /// <summary>
    /// Goes on as the open account of this server, with its saved login. False: it has none that still counts, or the viewer
    /// has not agreed to use the server without encryption; the login is then kept, and not sent.
    /// </summary>
    internal static bool TryRestore(Frame frame, Uri server, bool choose)
    {
        if (AppSettings.Servers.RequiresHttpApproval(server) || AppSettings.Servers.ActiveAccount is not { NeedsSignIn: false } account
            || StoredSignIns.RefreshToken(account) is not { } refresh) return false;
        Session.Restore(server, account, refresh); // Local adoption only, including the migrated access/profile proof.
        Session.ContinueToHome(frame, choose);
        return true;
    }

    private static void Show(Frame frame, RustAppEntry page)
    {
        frame.Navigate(typeof(RustAppPage), page);
        frame.BackStack.Clear();
    }
}
