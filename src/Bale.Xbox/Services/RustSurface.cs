using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;
using Windows.Graphics.Display;
using Windows.UI.Composition;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Hosting;
using static Bale.Xbox.Services.RustOverlayPieces;

namespace Bale.Xbox.Services;

/// <summary>Draws a passive overlay in the XAML element's slot while its source stays laid out.</summary>
internal sealed unsafe partial class RustSurface : IDisposable
{
    private const string Library = "bale_ui.dll";
    [DllImport(Library, ExactSpelling = true)] private static extern uint bale_ui_abi_version();
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_surface_open(
        nint compositor, nint root, byte* assets, nuint length, ulong* handle);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_surface_set(
        ulong handle, float scale, byte* json, nuint length);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_surface_close(ulong handle);

    private readonly FrameworkElement _source;
    private readonly FrameworkElement? _info;
    private readonly FrameworkElement? _before;
    private readonly (TextBlock Message, Button Retry)? _error;
#if DEBUG_SERVER
    internal ScrollViewer? Viewport { private get; init; }
#endif
    private readonly Grid _host = new() { IsHitTestVisible = false };
    private ContainerVisual? _visual;
    private ulong _handle;
    private string? _sent;
    private float _scale;
    private bool _watching;
    private long? _animationStart;
    private int _animationDuration;
    private long? _animated;
    private double _opacity = 1;

    internal RustSurface(FrameworkElement source, FrameworkElement? info = null, FrameworkElement? before = null,
        (TextBlock Message, Button Retry)? error = null)
    {
        _source = source;
        _info = info;
        _before = before;
        _error = error;
    }

    internal bool Drawing => _sent is not null;

#if DEBUG_SERVER
    internal static string DebugLine(string field, RustSurface? surface, string text)
    {
        if (surface?.Drawing != true) return string.Empty;
        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream))
        {
            json.WriteStartObject();
            json.WriteStartObject(field);
            json.WriteString("renderer", "rust");
            json.WriteString("text", text);
            json.WriteEndObject();
            json.WriteEndObject();
        }
        return "\n" + Encoding.UTF8.GetString(stream.ToArray());
    }
#endif

    internal void Show(long? animationStart = null, int duration = 0)
    {
        _animationStart = animationStart;
        _animationDuration = duration;
        if (_watching) return;
        if ((_before?.Parent ?? _source.Parent) is not Panel parent) return;
        _opacity = _source.Opacity;
        Canvas.SetZIndex(_host, Canvas.GetZIndex(_source));
        parent.Children.Insert(_before is null ? parent.Children.IndexOf(_source) + 1 : parent.Children.IndexOf(_before), _host);
        _source.LayoutUpdated += OnLayout;
        _source.Unloaded += OnUnloaded;
        if (_error is { } error)
        {
            error.Retry.GotFocus += OnErrorFocus;
            error.Retry.LostFocus += OnErrorFocus;
        }
#if DEBUG_SERVER
        if (Viewport is { } viewport) viewport.ViewChanged += OnScroll;
#endif
        _watching = true;
        Draw();
    }

#if DEBUG_SERVER
    private void OnScroll(object? sender, ScrollViewerViewChangedEventArgs e) => Draw();
#endif

    private void OnErrorFocus(object sender, RoutedEventArgs e) => Draw();
    private void OnLayout(object? sender, object e) => Draw();
    private void OnUnloaded(object sender, RoutedEventArgs e) => Dispose();

    private void Draw()
    {
        if (_source.Visibility != Visibility.Visible)
        {
            Dispose();
            return;
        }
        if (_source.ActualWidth <= 0 || _source.ActualHeight <= 0 || _host.ActualWidth <= 0) return;
        try
        {
            var json = Model();
            var scale = (float)DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;
            if (_handle == 0 && !Open())
            {
                Dispose();
                return;
            }
            if (_sent != json || _scale != scale)
            {
                var bytes = Encoding.UTF8.GetBytes(json);
                fixed (byte* data = bytes)
                    Marshal.ThrowExceptionForHR(bale_ui_surface_set(_handle, scale, data, (nuint)bytes.Length));
                _source.Opacity = 0;
                _sent = json;
                _scale = scale;
            }
            if (_animationStart is { } start && start != _animated)
            {
                Animate(start, _animationDuration);
                _animated = start;
            }
        }
        catch (Exception ex)
        {
            Log.Error("Rust overlay surface", ex);
            Dispose();
        }
    }

    private string Model()
    {
        if (_error is { } error)
        {
            using var stream = new MemoryStream();
            using (var json = new Utf8JsonWriter(stream))
            {
                json.WriteStartObject();
                json.WriteNumber("width", _host.ActualWidth);
                json.WriteNumber("height", _host.ActualHeight);
                json.WriteString("error", error.Message.Text);
                json.WriteString("retry", error.Retry.Content as string ?? string.Empty);
                json.WriteBoolean("focused", error.Retry.FocusState != FocusState.Unfocused);
                json.WriteEndObject();
            }
            return Encoding.UTF8.GetString(stream.ToArray());
        }
        var pieces = new List<Piece>();
        Snapshot(_source, _host, pieces, _source, fills: null, info: _info);
#if DEBUG_SERVER
        if (Viewport is { } viewport)
        {
            var clip = Bounds(viewport, _host);
            // The pane's outer box stays fixed. The rows scroll inside its viewport.
            pieces.RemoveAll(piece => piece is TextP text && (text.Rect.Bottom <= clip.Top || text.Rect.Top >= clip.Bottom));
            pieces.Insert(pieces.Count > 0 && pieces[0] is BoxP ? 1 : 0, new ClipP(clip));
        }
#endif
        return OverlayJson(new[] { pieces });
    }

    private bool Open()
    {
        if (bale_ui_abi_version() != RustUi.ExpectedAbi) return false;
        var compositor = Window.Current.Compositor;
        _visual = compositor.CreateContainerVisual();
        nint nativeCompositor = 0, nativeRoot = 0;
        try
        {
            nativeCompositor = WinRT.MarshalInspectable<object>.FromManaged(compositor);
            nativeRoot = WinRT.MarshalInspectable<object>.FromManaged(_visual);
            var assets = Encoding.UTF8.GetBytes(Path.Combine(Windows.ApplicationModel.Package.Current.InstalledLocation.Path, "Assets"));
            ulong handle = 0;
            fixed (byte* path = assets)
                Marshal.ThrowExceptionForHR(bale_ui_surface_open(nativeCompositor, nativeRoot, path, (nuint)assets.Length, &handle));
            _handle = handle;
            ElementCompositionPreview.SetElementChildVisual(_host, _visual);
            return true;
        }
        finally
        {
            if (nativeRoot != 0) Marshal.Release(nativeRoot);
            if (nativeCompositor != 0) Marshal.Release(nativeCompositor);
        }
    }

    private void Animate(long start, int duration)
    {
        if (_visual is not { } visual) return;
        const int fade = 300;
        var elapsed = (int)Math.Clamp(Environment.TickCount64 - start, 0, duration - 1);
        var remaining = duration - elapsed;
        var compositor = visual.Compositor;
        using var easing = compositor.CreateLinearEasingFunction();
        using var opacity = compositor.CreateScalarKeyFrameAnimation();
        opacity.Duration = TimeSpan.FromMilliseconds(remaining);
        opacity.InsertKeyFrame(0, Math.Min(1, Math.Min(elapsed, remaining) / (float)fade), easing);
        if (elapsed < fade) opacity.InsertKeyFrame((fade - elapsed) / (float)remaining, 1, easing);
        if (remaining > fade) opacity.InsertKeyFrame(1 - fade / (float)remaining, 1, easing);
        opacity.InsertKeyFrame(1, 0, easing);
        visual.StartAnimation(nameof(Visual.Opacity), opacity);
        if (elapsed >= fade) return;
        using var slide = compositor.CreateScalarKeyFrameAnimation();
        slide.Duration = TimeSpan.FromMilliseconds(fade - elapsed);
        slide.InsertKeyFrame(0, -(float)_source.ActualWidth / 2 * (1 - elapsed / (float)fade), easing);
        slide.InsertKeyFrame(1, 0, easing);
        visual.StartAnimation("Offset.X", slide);
    }

    public void Dispose()
    {
        if (!_watching) return;
        _watching = false;
        _source.LayoutUpdated -= OnLayout;
        _source.Unloaded -= OnUnloaded;
#if DEBUG_SERVER
        if (Viewport is { } viewport) viewport.ViewChanged -= OnScroll;
#endif
        if (_error is { } error)
        {
            error.Retry.GotFocus -= OnErrorFocus;
            error.Retry.LostFocus -= OnErrorFocus;
        }
        _source.Opacity = _opacity;
        ElementCompositionPreview.SetElementChildVisual(_host, null);
        if (_handle != 0) bale_ui_surface_close(_handle);
        _handle = 0;
        _visual?.Dispose();
        _visual = null;
        if (_host.Parent is Panel parent) parent.Children.Remove(_host);
        _sent = null;
        _animated = null;
    }
}
