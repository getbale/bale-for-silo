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
    private readonly FrameworkElement? _before;
    private readonly (TextBlock Message, Button Retry)? _error;
    private readonly string? _playerError;
    private readonly Grid _host = new() { IsHitTestVisible = false };
    private ContainerVisual? _visual;
    private ulong _handle;
    private string? _sent;
    private float _scale;
    private bool _watching;
    private double _opacity = 1;

    internal RustSurface(FrameworkElement source, FrameworkElement? before = null,
        (TextBlock Message, Button Retry)? error = null, string? playerError = null)
    {
        _source = source;
        _playerError = playerError;
        _before = before;
        _error = error;
    }

    internal bool Drawing => _sent is not null;

#if DEBUG_SERVER
    internal static string DebugLine(string field, RustSurface? surface, string text) =>
        DebugLine(field, surface?.Drawing == true, text);

    internal static string DebugLine(string field, bool drawing, string text)
    {
        if (!drawing) return string.Empty;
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

    internal void Show()
    {
        if (_watching) return;
        if ((_before?.Parent ?? _source.Parent) is not Panel parent) return;
        _opacity = _source.Opacity;
        Canvas.SetZIndex(_host, _playerError is null ? Canvas.GetZIndex(_source) : 1);
        parent.Children.Insert(_before is null ? parent.Children.IndexOf(_source) + 1 : parent.Children.IndexOf(_before), _host);
        _source.LayoutUpdated += OnLayout;
        _source.Unloaded += OnUnloaded;
        if (_error is { } error)
        {
            error.Retry.GotFocus += OnErrorFocus;
            error.Retry.LostFocus += OnErrorFocus;
        }
        _watching = true;
        Draw();
    }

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
                if (_playerError is null) _source.Opacity = 0;
                _sent = json;
                _scale = scale;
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
        if (_playerError is not null || _error is not null)
        {
            using var stream = new MemoryStream();
            using (var json = new Utf8JsonWriter(stream))
            {
                json.WriteStartObject();
                json.WriteNumber("width", _host.ActualWidth);
                json.WriteNumber("height", _host.ActualHeight);
                json.WriteString("error", _playerError ?? _error?.Message.Text);
                json.WriteString("retry", _error?.Retry.Content as string ?? "Retry");
                json.WriteBoolean("focused", _error?.Retry.FocusState != FocusState.Unfocused);
                json.WriteEndObject();
            }
            return Encoding.UTF8.GetString(stream.ToArray());
        }
        var pieces = new List<Piece>();
        Snapshot(_source, _host, pieces, _source, fills: null);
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

    public void Dispose()
    {
        if (!_watching) return;
        _watching = false;
        _source.LayoutUpdated -= OnLayout;
        _source.Unloaded -= OnUnloaded;
        if (_error is { } error)
        {
            error.Retry.GotFocus -= OnErrorFocus;
            error.Retry.LostFocus -= OnErrorFocus;
        }
        if (_playerError is null) _source.Opacity = _opacity;
        ElementCompositionPreview.SetElementChildVisual(_host, null);
        if (_handle != 0) bale_ui_surface_close(_handle);
        _handle = 0;
        _visual?.Dispose();
        _visual = null;
        if (_host.Parent is Panel parent) parent.Children.Remove(_host);
        _sent = null;
    }
}
