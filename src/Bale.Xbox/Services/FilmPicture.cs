using System.Runtime.InteropServices;
using Bale.Core.Native;
using Windows.ApplicationModel.Core;
using Windows.Graphics.Display;
using Windows.Graphics.Display.Core;
using Windows.UI.Composition;
using Windows.UI.Core;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Hosting;

namespace Bale.Xbox.Services;

/// <summary>
/// Where the page shows a film: a visual as large as the window, which the film fills with a picture as large as the screen in raw
/// pixels. It is on an element of its own, so that it leaves the page with that element. UI thread only.
/// </summary>
internal sealed partial class FilmPicture : IDisposable
{
    private readonly Border _host;
    private readonly Canvas _view = new();
    private readonly ContainerVisual _place = Window.Current.Compositor.CreateContainerVisual();
    private readonly DisplayInformation _display = DisplayInformation.GetForCurrentView();
    private readonly HdmiDisplayInformation? _hdmi;
    private (uint Width, uint Height) _size;
    private bool _isGone;
#if DEBUG_SERVER
    private readonly DebugGpuMemory.PlayerSwapChain _memory = new();
    private uint? _format;
#endif

    internal FilmPicture(ulong film, Border host)
    {
        (Film, _host) = (film, host);
        ElementCompositionPreview.SetElementChildVisual(_view, _place);
        host.Child = _view;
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

    /// <summary>The number of the film that it shows.</summary>
    internal ulong Film { get; }

    /// <summary>Lends the visual that the film fills, and says the size of the picture.</summary>
    internal void Show(Action<nint, (uint Width, uint Height)> open)
    {
        var place = WinRT.MarshalInspectable<object>.FromManaged(_place);
        try { open(place, _size); }
        finally { Marshal.Release(place); }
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
        _place.Size = new((float)bounds.Width, (float)bounds.Height);
        _size = (width, height);
        PlayerHost.ResizeFilm(Film, width, height);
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
        if (ReferenceEquals(_host.Child, _view)) _host.Child = null;
        // The swap chain is freed now rather than with this object, which waits for the garbage collector.
        _place.Children.RemoveAll();
    }
}
