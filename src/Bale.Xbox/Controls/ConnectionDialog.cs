using Bale.Xbox.Services;
using Windows.UI.Xaml.Controls;

namespace Bale.Xbox.Controls;

/// <summary>Asks before connecting to a server without encryption.</summary>
public sealed partial class ConnectionDialog : UserControl
{
    private readonly SkylineModalDialog Dialog = new();

    public bool IsOpen => Dialog.IsOpen;
    public event Action? Confirmed;
    public event Action? Dismissed;

    public ConnectionDialog()
    {
        IsTabStop = false;
        IsHitTestVisible = false;
        Content = Dialog;
        Dialog.PrimaryClicked += () => { IsHitTestVisible = false; Confirmed?.Invoke(); };
        Dialog.Dismissed += () => { IsHitTestVisible = false; Dismissed?.Invoke(); };
        Unloaded += (_, _) => Hide();
    }

    public void ShowHttp(string host)
    {
        IsHitTestVisible = true;
        Dialog.ShowModal(
            title: "Connect without encryption?",
            message: $"Your password and what you watch will be sent unencrypted to {host}. Only do this on a network you trust.",
            primaryLabel: "Connect",
            secondaryLabel: "Cancel",
            initialFocus: SkylineModalDialogAction.Secondary,
            primaryDismisses: false,
            secondaryDismisses: true);
    }

    public void Hide()
    {
        Dialog.Hide();
        IsHitTestVisible = false;
    }

    public bool Dismiss() => Dialog.Dismiss();
}
