using System.Numerics;
using System.Runtime.CompilerServices;
using Bale.Core.Layout;
using Windows.Foundation;
using Windows.UI;
using Windows.UI.Composition;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Hosting;
using Windows.UI.Xaml.Media;

namespace Bale.Xbox.Services;

/// <summary>
/// The layout v2 edge fade of one scrolling row or grid (ui-spec §2.3 rule 4, <see cref="EdgeFadeMask"/>): one fixed opacity
/// mask the cards move under. Only the margins go through Composition. The host's template root is clipped to the mask's
/// opaque part, so everything inside the safe area (cards, captions and the focus rings that end on the safe lines) stays
/// XAML's own rendering. Each margin band is redrawn in the host's child visual from a live capture of the template's
/// scroller (a CompositionVisualSurface the size of the band only) through a linear gradient: opacity 1 on the safe line, 0
/// at the screen edge. The compositor renders the capture every frame it draws, so independent scroll animations fade
/// continuously, and a capture that fails loses only the margin hint, never the row. Nothing here follows the scroll offset.
/// The host can have a control template or explicit children. Its first child takes the clip, and that
/// child's only child is the stationary capture source.
/// </summary>
internal sealed partial class EdgeFade : IUiResource, IDisposable
{
    private static readonly ConditionalWeakTable<FrameworkElement, EdgeFade> Fades = new();

    private readonly FrameworkElement _host;
    private readonly bool _vertical;
    private readonly LayoutBand? _topFade;
    private readonly List<CompositionVisualSurface> _surfaces = new();
    private ContainerVisual? _root;
    private Visual? _clipped;
    private EdgeFadeMask? _mask;
    private bool _loggedFailure;
    private bool _disposed;

    private EdgeFade(FrameworkElement host, bool vertical, LayoutBand? topFade)
    {
        _host = host;
        _vertical = vertical;
        _topFade = topFade;
        host.Loaded += OnLoaded;
        host.Unloaded += OnUnloaded;
        host.SizeChanged += OnSizeChanged;
    }

    /// <summary>Masks <paramref name="host"/>'s side margins (a row) or its top and bottom margins (a <paramref name="vertical"/> grid).</summary>
    internal static EdgeFade Attach(FrameworkElement host, bool vertical, LayoutBand? topFade = null)
    {
        if (Fades.TryGetValue(host, out var old)) old.Dispose();
        Fades.Remove(host);
        var fade = new EdgeFade(host, vertical, topFade);
        Fades.Add(host, fade);
        UiResidency.Register(host, fade);
        fade.Restore();
        return fade;
    }

    public UiResourceCounts Registration => new(Surfaces: 2);
    public UiResourceCounts Resident => new(Surfaces: _surfaces.Count);

    private void OnLoaded(object sender, RoutedEventArgs args) => Restore();
    private void OnUnloaded(object sender, RoutedEventArgs args) => Release();

    private void OnSizeChanged(object sender, SizeChangedEventArgs args)
    {
        // A new size or position moves the safe lines inside the viewport: rebuild the bands for it.
        if (_root is null || Measure() != _mask)
        {
            Release();
            Restore();
        }
    }

    public UiResourceCounts Restore()
    {
        if (_disposed || _root is not null || UiResidency.IsSuppressed || !_host.IsLoaded) return default;
        try
        {
            if (Parts() is not var (clipped, source) || Measure() is not { } mask
                || (mask.Start is null && mask.End is null)) return default;
            var compositor = ElementCompositionPreview.GetElementVisual(_host).Compositor;
            var sourceVisual = ElementCompositionPreview.GetElementVisual(source);
            var sourceOrigin = Origin(source);
            var root = compositor.CreateContainerVisual();
            foreach (var ramp in new[] { mask.Start, mask.End })
            {
                if (ramp is { } band) root.Children.InsertAtTop(CreateBand(compositor, sourceVisual, sourceOrigin, band));
            }

            // XAML keeps drawing the opaque part; the clip hands each margin to its band.
            var origin = Along(Origin(clipped));
            var start = (float)(mask.OpaqueStart - origin);
            var end = (float)(Length(clipped) - (mask.OpaqueEnd - origin));
            var clip = _vertical ? compositor.CreateInsetClip(0, start, 0, end) : compositor.CreateInsetClip(start, 0, end, 0);

            ElementCompositionPreview.SetElementChildVisual(_host, root);
            _root = root;
            _mask = mask;
            // Last: a failure above leaves XAML's whole, unclipped rendering (no fade) rather than a clipped row without bands.
            _clipped = ElementCompositionPreview.GetElementVisual(clipped);
            _clipped.Clip = clip;
            return Resident;
        }
        catch (Exception ex)
        {
            if (!_loggedFailure) Log.Error("Edge fade", ex);
            _loggedFailure = true;
            Release();
            return default;
        }
    }

    private SpriteVisual CreateBand(Compositor compositor, Visual source, Point sourceOrigin, EdgeRamp ramp)
    {
        var offset = _vertical ? new Vector2(0, (float)ramp.BandStart) : new Vector2((float)ramp.BandStart, 0);
        var size = _vertical
            ? new Vector2((float)_host.ActualWidth, (float)ramp.BandLength)
            : new Vector2((float)ramp.BandLength, (float)_host.ActualHeight);
        var surface = compositor.CreateVisualSurface();
        _surfaces.Add(surface);
        surface.SourceVisual = source;
        surface.SourceOffset = offset - new Vector2((float)sourceOrigin.X, (float)sourceOrigin.Y);
        surface.SourceSize = size;

        // The gradient runs from the ramp's clear end to its opaque end, which may lie past a band the viewport cuts.
        var mask = compositor.CreateLinearGradientBrush();
        var axis = _vertical ? Vector2.UnitY : Vector2.UnitX;
        mask.StartPoint = axis * (float)((ramp.Clear - ramp.BandStart) / ramp.BandLength);
        mask.EndPoint = axis * (float)((ramp.Opaque - ramp.BandStart) / ramp.BandLength);
        mask.ColorStops.Add(compositor.CreateColorGradientStop(0, Alpha(LayoutColors.EdgeFadeClearOpacity)));
        mask.ColorStops.Add(compositor.CreateColorGradientStop(1, Alpha(LayoutColors.EdgeFadeOpaqueOpacity)));

        var brush = compositor.CreateMaskBrush();
        brush.Source = compositor.CreateSurfaceBrush(surface);
        brush.Mask = mask;
        var band = compositor.CreateSpriteVisual();
        band.Brush = brush;
        band.Offset = new Vector3(offset, 0);
        band.Size = size;
        return band;
    }

    public UiResourceCounts Release()
    {
        var released = Resident;
        if (_clipped is not null)
        {
            _clipped.Clip = null;
            _clipped = null;
        }
        if (_root is not null)
        {
            ElementCompositionPreview.SetElementChildVisual(_host, null);
            _root.Children.RemoveAll();
        }
        // XAML may still walk the detached hand-in tree for hit testing (UiShadow): its visuals are left to Composition, but the
        // band captures are surfaces and close now, which frees their textures.
        _root = null;
        foreach (var surface in _surfaces) surface.Dispose();
        _surfaces.Clear();
        _mask = null;
        return released;
    }

    public void Dispose()
    {
        if (_disposed) return;
        _disposed = true;
        _host.Loaded -= OnLoaded;
        _host.Unloaded -= OnUnloaded;
        _host.SizeChanged -= OnSizeChanged;
        Release();
        UiResidency.Forget(_host, this);
        if (Fades.TryGetValue(_host, out var current) && ReferenceEquals(current, this)) Fades.Remove(_host);
    }

    // The mask in the host's own coordinates, from where the host sits on the canvas (the window is the 960x540 canvas).
    private EdgeFadeMask? Measure()
    {
        if (!_host.IsLoaded || _host.ActualWidth <= 0 || _host.ActualHeight <= 0) return null;
        var origin = _host.TransformToVisual(null).TransformPoint(default);
        var tokens = LayoutV2.Tokens;
        if (!_vertical) return EdgeFadeMask.ForRow(tokens, origin.X, _host.ActualWidth);
        return _topFade is { } topFade
            ? EdgeFadeMask.ForGrid(tokens, origin.Y, _host.ActualHeight, topFade)
            : EdgeFadeMask.ForGrid(tokens, origin.Y, _host.ActualHeight);
    }

    // The bands sit above the clipped child so their capture is rendered outside its clip.
    private (UIElement Clipped, UIElement Source)? Parts()
    {
        if (VisualTreeHelper.GetChildrenCount(_host) != 1 || VisualTreeHelper.GetChild(_host, 0) is not UIElement clipped
            || VisualTreeHelper.GetChildrenCount(clipped) != 1 || VisualTreeHelper.GetChild(clipped, 0) is not UIElement source)
        {
            return null;
        }
        return (clipped, source);
    }

    private Point Origin(UIElement element) => element.TransformToVisual(_host).TransformPoint(default);
    private double Along(Point point) => _vertical ? point.Y : point.X;
    private double Length(UIElement element) => element is FrameworkElement framework
        ? _vertical ? framework.ActualHeight : framework.ActualWidth
        : _vertical ? _host.ActualHeight : _host.ActualWidth;

    private static Color Alpha(double opacity) => Color.FromArgb((byte)Math.Round(255 * opacity), 255, 255, 255);
}
