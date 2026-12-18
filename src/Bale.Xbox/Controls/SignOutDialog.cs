using Bale.Core.Connection;
using Bale.Xbox.Services;
using Windows.UI.Xaml.Controls;

namespace Bale.Xbox.Controls;

/// <summary>
/// Sign out of the open account (ui-components.md B.4), shared by the shell, Settings and Who's watching; Accounts shows
/// the same text. Signing out of a server's only account removes the server too, as Apple TV.
/// </summary>
public sealed partial class SignOutDialog : UserControl
{
    private readonly SkylineModalDialog Dialog = new();

    public SignOutDialog()
    {
        IsTabStop = false;
        IsHitTestVisible = false;
        Content = Dialog;
        Dialog.DestructiveClicked += () => { IsHitTestVisible = false; SignOutRequested?.Invoke(RemovesServer); };
        Dialog.Dismissed += () => { IsHitTestVisible = false; Dismissed?.Invoke(); };
        Unloaded += (_, _) => Hide();
    }

    /// <summary>Confirmed; true when the server goes with its only account.</summary>
    public event Action<bool>? SignOutRequested;
    public event Action? Dismissed;
    public bool IsOpen => Dialog.IsOpen;

    /// <summary>Read again when confirmed: an account may have been added or dropped behind the dialog.</summary>
    private static bool RemovesServer => AppSettings.Servers.ActiveAccount is { } account
        ? AccountsSettings.IsOnlyAccount(account, AppSettings.Servers.AccountsOn(account.ServerId))
        : AppSettings.Servers.Active is { } server && AppSettings.Servers.AccountsOn(server.Id).Count == 0;

    public void Show()
    {
        if (IsOpen) return;
        var title = AppSettings.Servers.ActiveAccount is { } account ? AccountsSettings.SignOutTitle(account) : AccountsSettings.SignOut + "?";
        IsHitTestVisible = true;
        Dialog.Show(title, AccountsSettings.SignOutMessage(RemovesServer), AccountsSettings.SignOut);
    }

    public void Hide()
    {
        Dialog.Hide();
        IsHitTestVisible = false;
    }

    internal XamlFocusRouter.Binding RouterZone() => Dialog.RouterActions();

    public bool Dismiss() => Dialog.Dismiss();
}
