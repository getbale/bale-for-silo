using System.Numerics;
using Bale.Core.Playback;
using Windows.UI.Composition;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Hosting;
using Windows.UI.Xaml.Media;

namespace Bale.Xbox.Services;

/// <summary>
/// Owns the resident wash surfaces. Keep the original brush until the first decode, and keep an
/// opaque outgoing wash under its replacement until the compositor has finished blending it.
/// </summary>
internal sealed partial class DitheredGradient : IUiResource, IDisposable
#if DEBUG_SERVER
    , IDebugArtworkMemory
#endif
{
    private readonly FrameworkElement _host;
    private readonly SpriteVisual? _fallback;
    private ContainerVisual? _root;
    private readonly Action<bool>? _showFallback;
    private readonly GradientBitmap.Shared? _shared;
    private readonly CubicBezierEasingFunction? _easing;
    private readonly GradientBitmap.Mode _mode;
    private GradientBitmap.Ramp? _top;
    private GradientBitmap.Ramp? _under;
    private XamlRoot? _xamlRoot;
    private CancellationTokenSource? _pending;
    private CompositionScopedBatch? _fade;
    private Layer? _current;
    private Layer? _outgoing;
    private (int Revision, int Width, int Height) _started;
    private int _revision;
    private bool _disposed;

    internal DitheredGradient(FrameworkElement host, GradientBitmap.Mode mode,
        SpriteVisual? fallback = null, CubicBezierEasingFunction? easing = null, Action<bool>? showFallback = null,
        GradientBitmap.Shared? shared = null)
    {
        _host = host;
        _mode = mode;
        _showFallback = showFallback;
        _shared = shared;
        _easing = easing;
        _fallback = fallback;
        host.Loaded += OnLoaded;
        host.Unloaded += OnUnloaded;
        host.SizeChanged += OnSizeChanged;
        UiResidency.Register(host, this);
        if (host.IsLoaded) WatchRoot();
    }

    internal void Show(GradientBitmap.Ramp top, GradientBitmap.Ramp? under = null)
    {
        _top = top;
        _under = under;
        _revision++;
        _pending?.Cancel();
        Restore();
    }

    internal bool HasSurface => _current is not null;

    public UiResourceCounts Registration => new(Surfaces: 1);
    public UiResourceCounts Resident => new(Surfaces: (_current is null ? 0 : 1) + (_outgoing is null ? 0 : 1));

#if DEBUG_SERVER
    public long EstimatedDecodedBytes => (_current?.EstimatedDecodedBytes ?? 0) + (_outgoing?.EstimatedDecodedBytes ?? 0);
#endif

    public UiResourceCounts Restore()
    {
        if (_disposed || UiResidency.IsSuppressed || !_host.IsLoaded) return default;
        if (_top is not { } top || _pending is not null || _fade is not null) return default;
        if (_root is null)
        {
            var compositor = ElementCompositionPreview.GetElementVisual(_host).Compositor;
            var root = compositor.CreateContainerVisual();
            root.RelativeSizeAdjustment = Vector2.One;
            if (_fallback is not null) root.Children.InsertAtBottom(_fallback);
            ElementCompositionPreview.SetElementChildVisual(_host, root);
            _root = root;
        }
        var (width, height) = GradientBitmap.PixelSize(_host);
        if (width == 0 || height == 0 || _started == (_revision, width, height)) return default;
        _started = (_revision, width, height);
        if (_shared?.Find(width, height, top) is { } ready)
        {
            Present(_root, ready);
            return new(Surfaces: 1);
        }
        var pending = _pending = new();
        _ = UpdateAsync(width, height, top, _under, pending);
        return new(Surfaces: 1);
    }

    private async Task UpdateAsync(int width, int height, GradientBitmap.Ramp top,
        GradientBitmap.Ramp? under, CancellationTokenSource pending)
    {
        LoadedImageSurface? surface = null;
        try
        {
            surface = await GradientBitmap.LoadAsync(width, height, _mode, top, under, pending.Token);
            if (surface is null || pending.IsCancellationRequested || UiResidency.IsSuppressed
                || !_host.IsLoaded || (width, height) != GradientBitmap.PixelSize(_host)
                || _root is not { } root) return;

            _shared?.Keep(width, height, top, surface);
            var shown = surface;
            surface = null;
            Present(root, shown);
        }
        catch (OperationCanceledException) when (pending.IsCancellationRequested) { }
        catch (Exception ex) { Log.Error("Gradient bitmap", ex); }
        finally
        {
            surface?.Dispose();
            _pending = null;
            pending.Dispose();
            Restore(); // Coalesce changes during the render to the current request.
        }
    }

    private void Present(ContainerVisual root, LoadedImageSurface surface)
    {
        var compositor = root.Compositor;
        var next = new Layer(compositor, surface, owned: _shared is null);
        var previous = _current;
        if (previous is not null && _easing is { } easing)
        {
            next.Visual.Opacity = 0;
            root.Children.InsertAtTop(next.Visual);
            _current = next;
            _outgoing = previous;
            var batch = _fade = compositor.CreateScopedBatch(CompositionBatchTypes.Animation);
            batch.Completed += OnFaded;
            using var animation = compositor.CreateScalarKeyFrameAnimation();
            animation.InsertKeyFrame(0, 0);
            animation.InsertKeyFrame(1, 1, easing);
            animation.Duration = TimeSpan.FromMilliseconds(500);
            next.Visual.StartAnimation(nameof(Visual.Opacity), animation);
            batch.End();
        }
        else
        {
            root.Children.InsertAtTop(next.Visual);
            _current = next;
            Remove(previous);
        }
        _showFallback?.Invoke(false);
#if DEBUG_SERVER
        UiResidency.ArtworkChanged();
#endif
    }

    private void OnFaded(object sender, CompositionBatchCompletedEventArgs args)
    {
        if (!ReferenceEquals(_fade, sender)) return;
        ClearFade();
        if (_current is { } current)
        {
            current.Visual.StopAnimation(nameof(Visual.Opacity));
            current.Visual.Opacity = 1;
        }
        Remove(_outgoing);
        _outgoing = null;
#if DEBUG_SERVER
        UiResidency.ArtworkChanged();
#endif
        Restore();
    }

    private void ClearFade()
    {
        if (_fade is not { } fade) return;
        fade.Completed -= OnFaded;
        fade.Dispose();
        _fade = null;
    }

    private void Remove(Layer? layer)
    {
        if (layer is null) return;
        _root?.Children.Remove(layer.Visual);
        layer.Dispose();
    }

    public UiResourceCounts Release()
    {
        var released = Resident;
        _pending?.Cancel();
        _started = default;
        if (_root is not null)
        {
            ElementCompositionPreview.SetElementChildVisual(_host, null);
            _root.Children.RemoveAll();
            _root = null;
        }
        ClearFade();
        Remove(_outgoing);
        Remove(_current);
        _outgoing = _current = null;
        _showFallback?.Invoke(true);
        return released;
    }

    private void OnLoaded(object sender, RoutedEventArgs args)
    {
        WatchRoot();
        Restore();
    }

    private void OnUnloaded(object sender, RoutedEventArgs args)
    {
        UnwatchRoot();
        Release();
    }

    private void WatchRoot()
    {
        if (_host.XamlRoot is not { } root || _xamlRoot is not null) return;
        _xamlRoot = root;
        root.Changed += OnRootChanged;
    }

    private void UnwatchRoot()
    {
        if (_xamlRoot is not { } root) return;
        root.Changed -= OnRootChanged;
        _xamlRoot = null;
    }

    // An in-flight decode checks the latest size before presenting. If geometry changes
    // away and back before it is ready, its original bitmap can still be used.
    private void OnRootChanged(XamlRoot sender, XamlRootChangedEventArgs args) => Restore();
    private void OnSizeChanged(object sender, SizeChangedEventArgs args) => Restore();

    public void Dispose()
    {
        if (_disposed) return;
        _disposed = true;
        _host.Loaded -= OnLoaded;
        _host.Unloaded -= OnUnloaded;
        _host.SizeChanged -= OnSizeChanged;
        UnwatchRoot();
        Release();
        UiResidency.Forget(_host, this);
    }

    private sealed partial class Layer : IDisposable
    {
        private readonly LoadedImageSurface _surface;
        private readonly bool _owned;
        private readonly CompositionSurfaceBrush _brush;
        public SpriteVisual Visual { get; }

        public Layer(Compositor compositor, LoadedImageSurface surface, bool owned)
        {
            _surface = surface;
            _owned = owned;
            _brush = compositor.CreateSurfaceBrush(surface);
            _brush.Stretch = CompositionStretch.Fill;
            // Bilinear filtering averages the R2 pattern before the final 8-bit output.
            _brush.BitmapInterpolationMode = CompositionBitmapInterpolationMode.NearestNeighbor;
            Visual = compositor.CreateSpriteVisual();
            Visual.RelativeSizeAdjustment = Vector2.One;
            Visual.Brush = _brush;
        }

#if DEBUG_SERVER
        internal long EstimatedDecodedBytes =>
            DebugArtworkMemory.Pixels(_surface.DecodedPhysicalSize.Width, _surface.DecodedPhysicalSize.Height);
#endif

        public void Dispose()
        {
            // XAML hit-testing can still walk a detached visual. Release its backing surface
            // and brush while allowing XAML's reference to the visual to run out naturally.
            Visual.StopAnimation(nameof(Visual.Opacity));
            Visual.Brush = null;
            _brush.Surface = null;
            _brush.Dispose();
            if (_owned) _surface.Dispose();
        }
    }
}
