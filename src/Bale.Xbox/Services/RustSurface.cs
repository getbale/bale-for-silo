using System.Runtime.InteropServices;
using System.Text;
using Windows.Graphics.Display;
using Windows.UI.Composition;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Hosting;
using static Bale.Xbox.Services.RustOverlayPieces;

namespace Bale.Xbox.Services;

/// <summary>Draws a passive overlay in the XAML element's slot while its source stays laid out.</summary>
internal sealed unsafe class RustSurface : IDisposable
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

    internal RustSurface(FrameworkElement source, FrameworkElement? info = null)
    {
        _source = source;
        _info = info;
    }

    internal bool Drawing => _sent is not null;

#if DEBUG_SERVER
    internal static string DebugLine(string field, RustSurface? surface, string text)
    {
        if (surface?.Drawing != true) return string.Empty;
        var entry = new System.Text.Json.Nodes.JsonObject
        {
            [field] = new System.Text.Json.Nodes.JsonObject { ["renderer"] = "rust", ["text"] = text },
        };
        return "\n" + entry.ToJsonString();
    }
#endif

    internal void Show(long? animationStart = null, int duration = 0)
    {
        _animationStart = animationStart;
        _animationDuration = duration;
        if (_watching) return;
        if (_source.Parent is not Panel parent) return;
        _opacity = _source.Opacity;
        Canvas.SetZIndex(_host, Canvas.GetZIndex(_source));
        parent.Children.Insert(parent.Children.IndexOf(_source) + 1, _host);
        _source.LayoutUpdated += OnLayout;
        _source.Unloaded += OnUnloaded;
        _watching = true;
        Draw();
    }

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
            var pieces = new List<Piece>();
            Snapshot(_source, _host, pieces, _source, fills: null, info: _info);
            var json = OverlayJson(new[] { pieces });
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
            WinRT.MarshalInspectable<object>.DisposeAbi(nativeRoot);
            WinRT.MarshalInspectable<object>.DisposeAbi(nativeCompositor);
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
