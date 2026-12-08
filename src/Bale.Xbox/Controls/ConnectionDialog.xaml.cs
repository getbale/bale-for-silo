using Bale.Xbox.Services;
using Windows.UI.Xaml.Controls;

namespace Bale.Xbox.Controls;

/// <summary>Connection/HTTP consent, server removal, account actions and profile deletion over the shared SkylineModalDialog.</summary>
public sealed partial class ConnectionDialog : UserControl
{
    private enum Mode { None, Http, Remove, Account, DeleteProfile }

    private Mode _mode;

    public bool IsOpen => Dialog.IsOpen;
    public event Action? Confirmed;
    /// <summary>The account page's second action (Sign Out).</summary>
    public event Action? Alternate;
    public event Action? Dismissed;

    public ConnectionDialog()
    {
        InitializeComponent();
        Dialog.PrimaryClicked += () =>
        {
            if (_mode == Mode.Http) { ResetMode(); Confirmed?.Invoke(); }
        };
        Dialog.SecondaryClicked += () =>
        {
            if (_mode == Mode.Account) { ResetMode(); Confirmed?.Invoke(); }
        };
        Dialog.DestructiveClicked += () =>
        {
            var mode = _mode;
            ResetMode();
            if (mode == Mode.Account) Alternate?.Invoke();
            else if (mode is Mode.Remove or Mode.DeleteProfile) Confirmed?.Invoke();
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

    /// <summary>ServerListView.swift:28: Remove server signs out of every account there; Cancel takes focus.</summary>
    public void ShowRemove(string name)
    {
        _mode = Mode.Remove;
        IsHitTestVisible = true;
        Dialog.ShowModal(
            title: $"Remove {name}?",
            message: "Signs out of every account on this server and removes it from this TV.",
            primaryLabel: "Cancel",
            destructiveLabel: "Remove server",
            initialFocus: SkylineModalDialogAction.Primary,
            primaryDismisses: true);
    }

    /// <summary>Account actions: who it is and its profiles, with Sign in again (focused) and Sign Out (destructive).</summary>
    public void ShowAccount(string name, string details)
    {
        _mode = Mode.Account;
        IsHitTestVisible = true;
        Dialog.ShowModal(
            title: name,
            message: string.IsNullOrEmpty(details) ? null : details,
            primaryLabel: "Cancel",
            secondaryLabel: "Sign in again",
            destructiveLabel: "Sign Out",
            initialFocus: SkylineModalDialogAction.Primary,
            primaryDismisses: true);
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
