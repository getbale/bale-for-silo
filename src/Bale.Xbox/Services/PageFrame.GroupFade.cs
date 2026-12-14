using System.Numerics;
using Windows.UI.Composition;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Hosting;

namespace Bale.Xbox.Services;

/// <summary>A page that draws itself as a composition visual (the Rust pages): <see cref="RustVisual"/> on <see cref="RustHost"/>.</summary>
internal interface IRustSurface
{
    UIElement RustHost { get; }

    Visual? RustVisual { get; }
}

public sealed partial class PageFrame
{
    private readonly List<(UIElement Host, Visual Content, LayerVisual Layer)> _groupFades = [];

    /// <summary>
    /// The crossfade animates a slot's opacity, and composition applies an ancestor's opacity to every visual on its
    /// own: a Rust page's scrims would fade over its backdrop instead of with it, washing the picture out mid-fade.
    /// For the fade only, each Rust page (also one inside the shell's frame) draws into a layer, faded as one picture.
    /// </summary>
    private void BeginGroupFade(params UIElement?[] pages)
    {
        foreach (var page in pages)
        {
            var surface = page switch
            {
                IRustSurface rust => rust,
                ShellPage shell => shell.FadeContentPage as IRustSurface,
                _ => null,
            };
            if (surface?.RustVisual is not { } content) continue;
            var host = surface.RustHost;
            if (!ReferenceEquals(ElementCompositionPreview.GetElementChildVisual(host), content)) continue;
            var layer = content.Compositor.CreateLayerVisual();
            layer.Size = host.ActualSize;
            ElementCompositionPreview.SetElementChildVisual(host, layer);
            layer.Children.InsertAtTop(content);
            _groupFades.Add((host, content, layer));
        }
    }

    /// <summary>Puts each layered page back as it was, unless the page replaced or dropped its visual meanwhile.</summary>
    private void EndGroupFade()
    {
        foreach (var (host, content, layer) in _groupFades)
        {
            layer.Children.RemoveAll();
            if (ReferenceEquals(ElementCompositionPreview.GetElementChildVisual(host), layer))
                ElementCompositionPreview.SetElementChildVisual(host, content);
            layer.Dispose();
        }
        _groupFades.Clear();
    }
}
