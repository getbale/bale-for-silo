using Bale.Core.Connection;
using Bale.Core.Native;
using Bale.Core.Settings;
using Windows.System;
using Windows.UI.Xaml;

namespace Bale.Xbox.Services;

/// <summary>
/// What the window asks the viewer over the page, and what the layer can't do itself for a dialog: make a QR code, and give a link
/// to the browser.
/// </summary>
internal static partial class OverlayLayer
{
    /// <summary>What was asked last, and what is done with the answer.</summary>
    private static (long Number, Action<bool> Answer)? _question;

    /// <summary>
    /// "Leave Bale?" (behavior-spec BK-1 item 5; owner 12-08, a deviation: no official app confirms), wherever Back would close
    /// the app. While it is open already, this does nothing (BK-2). False: nothing could ask.
    /// </summary>
    internal static bool AskToLeave()
    {
        if (!_isOpen) return false;
        var isNew = Ask(OverlayAsk.Leave(), isConfirmed =>
        {
            if (!isConfirmed)
            {
                PagesWindow.Tell(WindowEvent.LeaveDeclined());
                return;
            }
            Log.Info("back: leave confirmed");
            Application.Current.Exit();
        });
        if (isNew) Log.Info("back: leave prompt");
        return true;
    }

    /// <summary>
    /// Sign out of the open account (ui-components.md B.4), shared by the shell, Settings and Who's watching; Accounts shows the
    /// same text. Signing out of a server's only account removes the server too, as Apple TV.
    /// </summary>
    internal static void AskToSignOut()
    {
        var title = AppSettings.Servers.ActiveAccount is { } account ? AccountsSettings.SignOutTitle(account) : AccountsSettings.SignOut + "?";
        // Whether it does is read again when confirmed: an account may have been added or dropped behind the dialog.
        Ask(OverlayAsk.SignOut(title, AccountsSettings.SignOutMessage(RemovesServer), AccountsSettings.SignOut),
            isConfirmed => PagesWindow.Tell(WindowEvent.SignOutAnswered(isConfirmed ? RemovesServer : null)));
    }

    private static bool RemovesServer => AppSettings.Servers.ActiveAccount is { } account
        ? AccountsSettings.IsOnlyAccount(account, AppSettings.Servers.AccountsOn(account.ServerId))
        : AppSettings.Servers.Active is { } server && AppSettings.Servers.AccountsOn(server.Id).Count == 0;

    /// <summary>The answer never comes before this returns.</summary>
    private static bool Ask(byte[] ask, Action<bool> answer)
    {
        if (Ask(ask) is not (> 0 and var number)) return false;
        _question = (number, answer);
        return true;
    }

    /// <summary>The page that it was asked for leaves the screen: the question closes without an answer.</summary>
    internal static void LeaveQuestion()
    {
        if (_question is not { } question) return;
        _question = null;
        Ask(OverlayAsk.CloseQuestion(question.Number));
    }

    private static void Answered(long number, bool isConfirmed)
    {
        if (_question is not { } question || question.Number != number) return;
        _question = null;
        question.Answer(isConfirmed);
    }

    private static string? QrCode(string address)
    {
        try { return AboutLinks.QrSvg(address); }
        catch (Exception ex)
        {
            Log.Error("About link code", ex);
            return null;
        }
    }

    /// <summary>In the system's browser (Microsoft Edge on Xbox).</summary>
    private static async Task OpenLinkAsync(long number, string address)
    {
        var isOpened = false;
        try
        {
            isOpened = await Launcher.LaunchUriAsync(new Uri(address));
            if (!isOpened) Log.Info("About link: the system browser did not open the address.");
        }
        catch (Exception ex) { Log.Error("About link launch", ex); }
        Ask(OverlayAsk.LinkOpened(number, isOpened));
    }
}
