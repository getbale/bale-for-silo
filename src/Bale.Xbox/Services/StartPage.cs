using Bale.Core.Connection;
using Bale.Core.Native;
using Bale.Xbox.Views;
using Windows.UI.Xaml.Controls;

namespace Bale.Xbox.Services;

/// <summary>
/// The page that the servers and accounts on this Xbox lead to: at the app's start, and whenever the open account is another
/// one. Sign-in shows only when it has something to ask: an address, consent for HTTP, or a login.
/// </summary>
internal static class StartPage
{
    /// <summary>Opens it. No page behind it can be reached any more.</summary>
    /// <param name="choose">An account was just chosen on Change account: its picker waits for a choice.</param>
    internal static void Open(Frame frame, bool choose = false)
    {
        SignInReason reason;
        try
        {
            // The first time this also reads what is saved, before anything else asks for it.
            var opens = AppSession.OpenPage(DeviceIdentity.Current());
            if (opens.Read is { } read) Log.Info($"Server registry loaded servers={read.Servers} accounts={read.Accounts} pruned={read.Pruned}");
            Log.Info($"Connection route={opens.Page} launch={opens.IsStart}");
            if (opens.Page == AppOpens.ChangeAccount)
            {
                Show(frame, RustAppEntry.ChangeAccount());
                return;
            }
            if (opens.Page == AppOpens.Account)
            {
                Session.Restore(opens);
                Session.ContinueToHome(frame, choose);
                return;
            }
            reason = opens.Page == AppOpens.Address ? SignInReason.Address : SignInReason.Login;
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
        if (AppSession.OpenSaved(server) is not { } account) return false;
        Session.Restore(account);
        Session.ContinueToHome(frame, choose);
        return true;
    }

    private static void Show(Frame frame, RustAppEntry page)
    {
        frame.Navigate(typeof(RustAppPage), page);
        frame.BackStack.Clear();
    }
}
