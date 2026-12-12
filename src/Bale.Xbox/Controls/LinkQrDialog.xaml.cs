using Bale.Core.Settings;
using Bale.Xbox.Services;
using Windows.Storage.Streams;
using Windows.System;
using Windows.UI.Xaml.Automation;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Media.Imaging;

namespace Bale.Xbox.Controls;

/// <summary>
/// Settings › Server › About QR handoff (privacy policy and licenses) inside the shared SkylineModalDialog frame:
/// title, hint, QR code + address body, Done (focused) and Open in Edge. Back (on release) or outside tap dismisses.
/// </summary>
public sealed partial class LinkQrDialog : UserControl
{
    private string? _qrUrl;
    private string? _url;
    private bool _launching;

    public LinkQrDialog()
    {
        InitializeComponent();
        Dialog.Dismissing += () => Dismissing?.Invoke();
        Dialog.Dismissed += () => IsHitTestVisible = false;
        Dialog.SecondaryClicked += OpenInBrowser;
        Unloaded += (_, _) => Hide();
    }

    internal event Action? Dismissing;
    public bool IsOpen => Dialog.IsOpen;

    public void Show(string title, string message, string url, string qrName)
    {
        if (IsOpen) return;
        _url = url;
        AddressText.Text = url;
        AutomationProperties.SetName(QrImage, qrName);
        IsHitTestVisible = true;
        LoadQr(url);
#if DEBUG_SERVER
        // Where XAML wraps the address: its widest line under the style's MaxWidth.
        AddressText.Measure(new Windows.Foundation.Size(double.PositiveInfinity, double.PositiveInfinity));
        Dialog.RustQr = (AboutLinks.QrSvg(url), url, AddressText.DesiredSize.Width);
#endif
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

    private async void LoadQr(string url)
    {
        if (_qrUrl == url) return;
        _qrUrl = url;
        QrImage.Source = null;
        try
        {
            // The sign-in QR's path: managed PNG bytes, decoded by BitmapImage through UWP, not GDI+.
            using var stream = new InMemoryRandomAccessStream();
            using (var writer = new DataWriter(stream))
            {
                writer.WriteBytes(AboutLinks.QrPng(url));
                await writer.StoreAsync();
                writer.DetachStream();
            }
            stream.Seek(0);
            var image = new BitmapImage();
            await image.SetSourceAsync(stream);
            if (_qrUrl == url) QrImage.Source = image;
        }
        catch (Exception ex)
        {
            // The address below the code still reads; the next open tries again.
            if (_qrUrl == url) _qrUrl = null;
            Log.Error("About link QR", ex);
        }
    }
}
