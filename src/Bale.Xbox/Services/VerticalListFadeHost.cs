using System.Numerics;
using System.Runtime.CompilerServices;
using Bale.Core.Layout;
using Windows.UI;
using Windows.UI.Composition;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Hosting;

namespace Bale.Xbox.Services;

/// <summary>Uses one live viewport capture and one gradient for a scrolling list. The ScrollViewer
/// owns layout, clipping and input. Only the two edge stop colors change during scrolling.</summary>
internal sealed partial class VerticalListFadeHost : IUiResource, IDisposable
{
    private static readonly ConditionalWeakTable<ScrollViewer, VerticalListFadeHost> Fades = new();
    private static readonly Color Clear = Color.FromArgb(0, 255, 255, 255);
    private static readonly Color Opaque = Colors.White;
    private readonly ScrollViewer _scroller;
    private double _rowPitch;
    private readonly Grid _host = new();
    private readonly Grid _clipped = new();
    private readonly long _extentToken;
    private Visual? _sourceParent;
    private CompositionVisualSurface? _surface;
    private SpriteVisual? _sprite;
    private InsetClip? _clip;
    private CompositionColorGradientStop? _top;
    private CompositionColorGradientStop? _bottom;
    private CompositionColorGradientStop? _topOpaque;
    private CompositionColorGradientStop? _bottomOpaque;
    private VerticalListFade _mask;
    private Vector2 _size;
    private bool _failed;

    private VerticalListFadeHost(ScrollViewer scroller, double rowPitch, Thickness margin)
    {
        _scroller = scroller;
        _rowPitch = rowPitch;
        _clipped.Children.Add(scroller);
        _host.Children.Add(_clipped);
        _host.Margin = margin;
        _host.Loaded += OnLoaded;
        _host.Unloaded += OnUnloaded;
        _host.SizeChanged += OnSizeChanged;
        _scroller.ViewChanged += OnViewChanged;
        _extentToken = scroller.RegisterPropertyChangedCallback(ScrollViewer.ScrollableHeightProperty, OnExtentChanged);
        UiResidency.Register(_host, this);
    }

    public static Grid Wrap(ScrollViewer scroller, double rowPitch, Thickness margin)
    {
        var fade = new VerticalListFadeHost(scroller, rowPitch, margin);
        Fades.Add(scroller, fade);
        return fade._host;
    }

    public static double RowPitch(ScrollViewer scroller) =>
        Fades.TryGetValue(scroller, out var fade) ? fade._rowPitch : 0;

    /// <summary>Updates the row pitch of a list whose rows are measured only after layout (the fade is 3/4 of it).</summary>
    public static void SetRowPitch(ScrollViewer scroller, double rowPitch)
    {
        if (!Fades.TryGetValue(scroller, out var fade) || rowPitch <= 0 || fade._rowPitch == rowPitch) return;
        fade._rowPitch = rowPitch;
        fade._size = default;
        fade.Refresh();
    }

    public UiResourceCounts Registration => new(Surfaces: 1);
    public UiResourceCounts Resident => new(Surfaces: _surface is null ? 0 : 1);

    private void OnLoaded(object sender, RoutedEventArgs args) => Refresh();
    private void OnUnloaded(object sender, RoutedEventArgs args) => Release();
    private void OnSizeChanged(object sender, SizeChangedEventArgs args) => Refresh();
    private void OnExtentChanged(DependencyObject sender, DependencyProperty property) => Refresh();
    private void OnViewChanged(object? sender, ScrollViewerViewChangedEventArgs args) => Refresh();

    public UiResourceCounts Restore()
    {
        var wasResident = _surface is not null;
        Refresh();
        return wasResident ? default : Resident;
    }

    private void Refresh()
    {
        if (_failed || !_host.IsLoaded || UiResidency.IsSuppressed) return;
        var size = new Vector2((float)_host.ActualWidth, (float)_host.ActualHeight);
        var mask = VerticalListFade.Measure(_rowPitch, size.Y, _scroller.VerticalOffset, _scroller.ScrollableHeight);
        if ((!mask.Top && !mask.Bottom) || size.X <= 0 || size.Y <= 0)
        {
            if (_surface is not null) Release();
            return;
        }

        try
        {
            if (_surface is null) CreateMask();
            if (size != _size)
            {
                _surface!.SourceSize = size;
                _sprite!.Size = size;
                var innerStop = (float)(mask.Depth / size.Y);
                _topOpaque!.Offset = innerStop;
                _bottomOpaque!.Offset = 1 - innerStop;
                _clip!.TopInset = size.Y;
                _size = size;
            }

            if (mask.Top != _mask.Top) _top!.Color = mask.Top ? Clear : Opaque;
            if (mask.Bottom != _mask.Bottom) _bottom!.Color = mask.Bottom ? Clear : Opaque;
            _mask = mask;
            // Hide the direct rendering on the capture's parent, leaving the capture source intact.
            if (_sourceParent is null)
            {
                _sourceParent = ElementCompositionPreview.GetElementVisual(_clipped);
                _sourceParent.Clip = _clip;
            }
        }
        catch (Exception ex)
        {
            _failed = true;
            Log.Error("Vertical list fade", ex);
            Release();
        }
    }

    private void CreateMask()
    {
        var compositor = ElementCompositionPreview.GetElementVisual(_host).Compositor;
        _surface = compositor.CreateVisualSurface();
        _surface.SourceVisual = ElementCompositionPreview.GetElementVisual(_scroller);
        var gradient = compositor.CreateLinearGradientBrush();
        gradient.StartPoint = Vector2.Zero;
        gradient.EndPoint = Vector2.UnitY;
        _top = compositor.CreateColorGradientStop(0, Opaque);
        _topOpaque = compositor.CreateColorGradientStop(0, Opaque);
        _bottomOpaque = compositor.CreateColorGradientStop(1, Opaque);
        _bottom = compositor.CreateColorGradientStop(1, Opaque);
        gradient.ColorStops.Add(_top);
        gradient.ColorStops.Add(_topOpaque);
        gradient.ColorStops.Add(_bottomOpaque);
        gradient.ColorStops.Add(_bottom);
        var brush = compositor.CreateMaskBrush();
        brush.Source = compositor.CreateSurfaceBrush(_surface);
        brush.Mask = gradient;
        _sprite = compositor.CreateSpriteVisual();
        _sprite.Brush = brush;
        _clip = compositor.CreateInsetClip();
        ElementCompositionPreview.SetElementChildVisual(_host, _sprite);
    }

    public UiResourceCounts Release()
    {
        var released = Resident;
        if (_sourceParent is not null) _sourceParent.Clip = null;
        if (_sprite is not null) ElementCompositionPreview.SetElementChildVisual(_host, null);
        _surface?.Dispose();
        _sourceParent = null;
        _surface = null;
        _sprite = null;
        _clip = null;
        _top = _bottom = _topOpaque = _bottomOpaque = null;
        _mask = default;
        _size = default;
        return released;
    }

    public void Dispose()
    {
        _host.Loaded -= OnLoaded;
        _host.Unloaded -= OnUnloaded;
        _host.SizeChanged -= OnSizeChanged;
        _scroller.ViewChanged -= OnViewChanged;
        _scroller.UnregisterPropertyChangedCallback(ScrollViewer.ScrollableHeightProperty, _extentToken);
        Release();
        UiResidency.Forget(_host, this);
        Fades.Remove(_scroller);
    }
}
