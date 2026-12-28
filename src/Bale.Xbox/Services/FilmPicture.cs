using System.Runtime.InteropServices;
using Bale.Core.Native;
using Windows.ApplicationModel.Core;
using Windows.Graphics.Display;
using Windows.Graphics.Display.Core;
using Windows.UI.Core;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Media;

namespace Bale.Xbox.Services;

/// <summary>
/// Where the page shows a film: a SwapChainPanel as large as the screen in raw pixels, scaled back to view pixels. A SwapChainPanel
/// maps the pixels of its swap chain to view pixels, so without that only the top-left of the film would show. UI thread only.
/// </summary>
internal sealed partial class FilmPicture : IDisposable
{
    private readonly Film _film;
    private readonly Border _host;
    private readonly Canvas _canvas = new();
    private readonly SwapChainPanel _view = new();
    private readonly DisplayInformation _display = DisplayInformation.GetForCurrentView();
    private readonly HdmiDisplayInformation? _hdmi;
    private (uint Width, uint Height) _size;
    private bool _isGone;
#if DEBUG_SERVER
    private readonly DebugGpuMemory.PlayerSwapChain _memory = new();
    private uint? _format;
#endif

    internal FilmPicture(Film film, Border host)
    {
        (_film, _host) = (film, host);
        _canvas.Children.Add(_view);
        host.Child = _canvas;
        Layout();
        Window.Current.SizeChanged += OnWindowSizeChanged;
        // A display mode change (Bale's own HDMI switch, or the console's) changes the raw pixel size.
        _display.DpiChanged += OnDisplayChanged;
        try
        {
            _hdmi = HdmiDisplayInformation.GetForCurrentView();
            if (_hdmi is not null) _hdmi.DisplayModesChanged += OnHdmiModesChanged;
        }
        catch (Exception) { _hdmi = null; }
    }

    /// <summary>Lends the panel, which the film shows itself on, and its size.</summary>
    internal void Show(Action<nint, (uint Width, uint Height)> open)
    {
        var panel = WinRT.MarshalInspectable<object>.FromManaged(_view);
        try { open(panel, _size); }
        finally { Marshal.Release(panel); }
    }

#if DEBUG_SERVER
    /// <summary>The film has its picture, in surfaces of bale_gpu's format <paramref name="format"/>.</summary>
    internal void DebugCount(uint format)
    {
        _format = format;
        _memory.Set(_size.Width, _size.Height, format);
    }
#endif

    private void Layout()
    {
        var bounds = Window.Current.Bounds;
        var width = _display.ScreenWidthInRawPixels;
        var height = _display.ScreenHeightInRawPixels;
        if (width == 0 || height == 0 || bounds.Width <= 0 || bounds.Height <= 0)
        {
            width = (uint)Math.Max(1, Math.Round(bounds.Width * _display.RawPixelsPerViewPixel));
            height = (uint)Math.Max(1, Math.Round(bounds.Height * _display.RawPixelsPerViewPixel));
        }
        _view.Width = width;
        _view.Height = height;
        _view.RenderTransform = new ScaleTransform
        {
            ScaleX = bounds.Width / Math.Max(1, width),
            ScaleY = bounds.Height / Math.Max(1, height),
        };
        _size = (width, height);
        _film.Resize(width, height);
#if DEBUG_SERVER
        if (_format is { } format) _memory.Set(width, height, format);
#endif
    }

    private void OnWindowSizeChanged(object sender, WindowSizeChangedEventArgs e) => Layout();

    private void OnDisplayChanged(DisplayInformation sender, object args) => Layout();

    private void OnHdmiModesChanged(HdmiDisplayInformation sender, object args) =>
        _ = CoreApplication.MainView.CoreWindow.Dispatcher.RunAsync(CoreDispatcherPriority.Normal, () =>
        {
            if (!_isGone) Layout();
        });

    /// <summary>Takes the picture off the page.</summary>
    public void Dispose()
    {
        if (_isGone) return;
        _isGone = true;
        Window.Current.SizeChanged -= OnWindowSizeChanged;
        _display.DpiChanged -= OnDisplayChanged;
        if (_hdmi is not null) _hdmi.DisplayModesChanged -= OnHdmiModesChanged;
#if DEBUG_SERVER
        _memory.Dispose();
#endif
        if (ReferenceEquals(_host.Child, _canvas)) _host.Child = null;
    }
}
