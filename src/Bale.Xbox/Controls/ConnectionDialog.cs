using Bale.Xbox.Services;
using Windows.UI.Xaml.Controls;

namespace Bale.Xbox.Controls;

/// <summary>Connection/HTTP consent and profile deletion over the shared SkylineModalDialog.</summary>
public sealed partial class ConnectionDialog : UserControl
{
    private readonly SkylineModalDialog Dialog = new();

    private enum Mode { None, Http, DeleteProfile }

    private Mode _mode;

    public bool IsOpen => Dialog.IsOpen;
    public event Action? Confirmed;
    public event Action? Dismissed;

    public ConnectionDialog()
    {
        IsTabStop = false;
        IsHitTestVisible = false;
        Content = Dialog;
        Dialog.PrimaryClicked += () =>
        {
            if (_mode == Mode.Http) { ResetMode(); Confirmed?.Invoke(); }
        };
        Dialog.DestructiveClicked += () =>
        {
            var mode = _mode;
            ResetMode();
            if (mode == Mode.DeleteProfile) Confirmed?.Invoke();
        };
        Dialog.Dismissed += () => { ResetMode(); Dismissed?.Invoke(); };
        Unloaded += (_, _) => Hide();
    }

    public void ShowHttp(string host)
    {
        _mode = Mode.Http;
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

    public void ShowDeleteProfile(string name)
    {
        _mode = Mode.DeleteProfile;
        IsHitTestVisible = true;
        Dialog.ShowModal(
            title: $"Delete {name}?",
            message: "This cannot be undone.",
            primaryLabel: "Cancel",
            destructiveLabel: "Delete profile",
            initialFocus: SkylineModalDialogAction.Primary,
            primaryDismisses: true);
    }

    public void Hide()
    {
        Dialog.Hide();
        ResetMode();
    }

    public bool Dismiss() => Dialog.Dismiss();

    private void ResetMode()
    {
        _mode = Mode.None;
        IsHitTestVisible = false;
    }
}
