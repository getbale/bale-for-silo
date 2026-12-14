#if DEBUG_SERVER
using System.Numerics;
using Windows.UI.Composition;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Hosting;
using Windows.UI.Xaml.Media;

namespace Bale.Xbox.Services;

/// <summary>A page that Rust draws: its layer, for the debug readout.</summary>
internal interface IRustSurface
{
    RustPageLayer? RustLayer { get; }
}

/// <summary>
/// Where a Rust page's visual hangs on its host element: always inside one LayerVisual, for the page's whole life.
/// PageFrame's crossfade animates a slot's opacity, and composition applies an ancestor's opacity to each visual on its
/// own: without the layer a Rust page's scrims fade over its backdrop instead of with it and the page washes out
/// mid-fade. The layer flattens the page so it fades as one picture. Nothing is re-parented after Attach.
/// </summary>
internal sealed class RustPageLayer
{
    private readonly FrameworkElement _host;
    private readonly LayerVisual _layer;
    private readonly Visual _content;

    private RustPageLayer(FrameworkElement host, Visual content)
    {
        _host = host;
        _content = content;
        _layer = content.Compositor.CreateLayerVisual();
        _layer.Size = host.ActualSize;
        _layer.Children.InsertAtTop(content);
        ElementCompositionPreview.SetElementChildVisual(host, _layer);
        host.SizeChanged += OnSizeChanged;
    }

    /// <summary>Puts <paramref name="content"/> on <paramref name="host"/> inside the page's layer.</summary>
    internal static RustPageLayer Attach(FrameworkElement host, Visual content) => new(host, content);

    private void OnSizeChanged(object sender, SizeChangedEventArgs e) =>
        _layer.Size = new Vector2((float)e.NewSize.Width, (float)e.NewSize.Height);

    /// <summary>Takes the page off its host; the content stays the caller's to dispose.</summary>
    internal void Detach()
    {
        _host.SizeChanged -= OnSizeChanged;
        ElementCompositionPreview.SetElementChildVisual(_host, null);
        _layer.Children.RemoveAll();
        _layer.Dispose();
    }

    /// <summary>Debug: whether the page's visual is composed (on its host, in the layer, in the live tree) and its
    /// effective opacity (every XAML ancestor's and its handoff visual's, the layer's, the content's).</summary>
    internal string Describe()
    {
        var onHost = ElementCompositionPreview.GetElementChildVisual(_host) is LayerVisual;
        var inLayer = _layer.Children.Count > 0;
        var opacity = (double)_layer.Opacity * _content.Opacity;
        var inWindow = false;
        for (DependencyObject? node = _host; node is not null; node = VisualTreeHelper.GetParent(node))
        {
            if (node is UIElement element)
            {
                opacity *= element.Opacity * ElementCompositionPreview.GetElementVisual(element).Opacity;
                if (element.Visibility != Visibility.Visible) opacity = 0;
            }
            if (ReferenceEquals(node, Window.Current?.Content)) inWindow = true;
        }
        var attached = onHost && inLayer && inWindow && _host.IsLoaded;
        return $"attached={(attached ? "yes" : "no")} (host={(onHost ? "layer" : "none")}, layer children={_layer.Children.Count}, "
            + $"in window={(inWindow ? "yes" : "no")}), layer {_layer.Size.X:0}x{_layer.Size.Y:0}, visible={_layer.IsVisible && _content.IsVisible}, "
            + $"opacity {opacity:0.##}";
    }
}
#endif
