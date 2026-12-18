using Bale.Xbox.Services;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox.Controls;

/// <summary>A page that can stand the Leave Bale? confirmation in front of closing the app.</summary>
public interface ILeaveHost
{
    LeaveDialog LeavePrompt { get; }
}

/// <summary>
/// behavior-spec BK-1 item 5 (owner 12-08, deviation: no official app confirms): wherever Back would close
/// the app, ask "Leave Bale?". Stay takes focus first; Back in the dialog is Stay; Leave is not destructive.
/// </summary>
public sealed partial class LeaveDialog : UserControl
{
    private readonly SkylineModalDialog Dialog = new();

    public LeaveDialog()
    {
        IsTabStop = false;
        IsHitTestVisible = false;
        Content = Dialog;
        Dialog.Kind = Bale.Core.Layout.DialogKind.Leave;
        Dialog.SecondaryClicked += () =>
        {
            Log.Info("back: leave confirmed");
            Hide();
            Application.Current.Exit();
        };
        Dialog.Dismissed += () => { IsHitTestVisible = false; Dismissed?.Invoke(); };
        Unloaded += (_, _) => Hide();
    }

    /// <summary>Stay (or Back) closed the dialog.</summary>
    public event Action? Dismissed;

    public bool IsOpen => Dialog.IsOpen;

    /// <summary>Opens the dialog; a Back arriving while it is already open does nothing (BK-2).</summary>
    public void Show() => Show(returnFocus: null);

    private void Show(Action? returnFocus)
    {
        if (IsOpen) return;
#if DEBUG_SERVER
        if (returnFocus is null && FocusManager.GetFocusedElement() is Control opener)
            returnFocus = () => opener.Focus(FocusState.Programmatic);
#endif
        Log.Info("back: leave prompt");
        IsHitTestVisible = true;
        Dialog.ShowModal(
            title: "Leave Bale?",
            message: "Are you sure you want to leave the app?",
            primaryLabel: "Stay",
            secondaryLabel: "Leave",
            initialFocus: SkylineModalDialogAction.Primary,
            primaryDismisses: true,
            secondaryDismisses: false);
        Dialog.SetRustReturnFocus(returnFocus);
    }

    public void Hide()
    {
        Dialog.Hide();
        IsHitTestVisible = false;
    }

    internal XamlFocusRouter.Binding RouterZone() => Dialog.RouterActions();

    /// <summary>Asks before leaving when the frame's page hosts the dialog; false when nothing could ask.</summary>
    internal static bool Request(Frame frame)
    {
        if (frame.Content is not ILeaveHost host) return false;
        if (frame.Content is ShellPage shell)
        {
            host.LeavePrompt.Show(shell.CaptureRustBarFocus());
            return true;
        }
        host.LeavePrompt.Show();
        return true;
    }
}
