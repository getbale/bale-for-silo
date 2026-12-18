using Bale.Core.Settings;
using Bale.Xbox.Services;
using Windows.System;
using Windows.UI.Xaml.Controls;

namespace Bale.Xbox.Controls;

/// <summary>
/// Settings › Server › About QR handoff (privacy policy and licenses) in the shared SkylineModalDialog, drawn by Rust:
/// title, hint, QR code + address body, Done (focused) and Open in Edge. Back (on release) or outside tap dismisses.
/// </summary>
public sealed partial class LinkQrDialog : UserControl
{
    private readonly SkylineModalDialog Dialog = new();

    private string? _url;
    private bool _launching;

    public LinkQrDialog()
    {
        IsTabStop = false;
        IsHitTestVisible = false;
        Content = Dialog;
        Dialog.Dismissing += () => Dismissing?.Invoke();
        Dialog.Dismissed += () => IsHitTestVisible = false;
        Dialog.SecondaryClicked += OpenInBrowser;
        Unloaded += (_, _) => Hide();
    }

    internal event Action? Dismissing;
    public bool IsOpen => Dialog.IsOpen;

    /// <param name="qrName">What the code is called. Narrator reads the dialog's title and buttons; the code itself is
    /// Rust's drawing, so the name has no element to go on.</param>
    public void Show(string title, string message, string url, string qrName)
    {
        if (IsOpen) return;
        _url = url;
        IsHitTestVisible = true;
        // Rust draws the QR code and the address under it (the address wraps at 320 epx).
        Dialog.RustQr = (AboutLinks.QrSvg(url), url);
        Dialog.ShowModal(
            title: title,
            message: message,
            primaryLabel: "Done",
            secondaryLabel: "Open in Edge",
            initialFocus: SkylineModalDialogAction.Primary,
            primaryDismisses: true,
            secondaryStaysOpen: true);
    }

    public void Hide()
    {
        Dialog.Hide();
        IsHitTestVisible = false;
    }

    public bool Dismiss() => Dialog.Dismiss();

    /// <summary>
    /// Opens the address in the system browser (Microsoft Edge on Xbox), then closes the sheet the way Done does so focus
    /// returns to the row that opened it. A failed launch keeps the sheet open.
    /// </summary>
    private async void OpenInBrowser()
    {
        if (_launching || _url is not { } url) return;
        _launching = true;
        try
        {
            if (await Launcher.LaunchUriAsync(new Uri(url))) Dialog.Dismiss();
            else Log.Info("About link: the system browser did not open the address.");
        }
        catch (Exception ex)
        {
            Log.Error("About link launch", ex);
        }
        finally
        {
            _launching = false;
        }
    }
}
