using Bale.Core.Settings;
using Bale.Xbox.Services;
using Windows.Storage.Streams;
using Windows.UI.Xaml.Automation;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Media.Imaging;

namespace Bale.Xbox.Controls;

/// <summary>
/// Settings › Server › About QR handoff (privacy policy and licenses) inside the shared SkylineModalDialog frame:
/// title, hint, QR code + address body, and Done focused. Back (on release) or outside tap dismisses.
/// </summary>
public sealed partial class LinkQrDialog : UserControl
{
    private string? _qrUrl;

    public LinkQrDialog()
    {
        InitializeComponent();
        Dialog.Dismissing += () => Dismissing?.Invoke();
        Dialog.Dismissed += () => IsHitTestVisible = false;
        Unloaded += (_, _) => Hide();
    }

    internal event Action? Dismissing;
    public bool IsOpen => Dialog.IsOpen;

    public void Show(string title, string message, string url, string qrName)
    {
        if (IsOpen) return;
        AddressText.Text = url;
        AutomationProperties.SetName(QrImage, qrName);
        IsHitTestVisible = true;
        LoadQr(url);
        Dialog.ShowModal(
            title: title,
            message: message,
            primaryLabel: "Done",
            initialFocus: SkylineModalDialogAction.Primary,
            primaryDismisses: true);
    }

    public void Hide()
    {
        Dialog.Hide();
        IsHitTestVisible = false;
    }

    public bool Dismiss() => Dialog.Dismiss();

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
