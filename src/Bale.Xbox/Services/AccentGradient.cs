using System.Numerics;
using Bale.Core.Layout;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Shapes;

namespace Bale.Xbox.Services;

/// <summary>
/// ui-tokens.md §2.2, Accent gradient: the accent backdrop glowing over the page background. The page background of the
/// pages with no backdrop of their own. They share one bitmap, so moving between them shows it at once.
/// </summary>
internal static class AccentGradient
{
    private static readonly GradientBitmap.Shared SharedBitmap = new();
    private static (uint Backdrop, GradientBitmap.Ramp Ramp)? _ramp;

    /// <summary>Playback or the background took the pages' surfaces; drop the shared bitmap too.</summary>
    internal static void ReleaseMemory() => SharedBitmap.Release();

    /// <summary>Puts the gradient behind everything in a page's root, once the page's own content is in it.</summary>
    internal static void Attach(Grid root)
    {
        var host = new Rectangle { Fill = LayoutV2.Surface, IsHitTestVisible = false };
        Grid.SetRowSpan(host, Math.Max(1, root.RowDefinitions.Count));
        Grid.SetColumnSpan(host, Math.Max(1, root.ColumnDefinitions.Count));
        root.Children.Insert(0, host);

        var gradient = new DitheredGradient(host, GradientBitmap.Mode.Radial,
            showFallback: visible => host.Fill = visible ? LayoutV2.Surface : null, shared: SharedBitmap);
        uint? shown = null;
        void Show()
        {
            var backdrop = ProfileAccent.Backdrop;
            if (shown == backdrop) return;
            shown = backdrop;
            gradient.Show(Ramp(backdrop));
        }
        host.Loaded += (_, _) =>
        {
            ProfileAccent.Changed += Show;
            Show();
        };
        host.Unloaded += (_, _) => ProfileAccent.Changed -= Show;
    }

    /// <summary>One ramp per colour: the shared bitmap is matched by its ramp.</summary>
    private static GradientBitmap.Ramp Ramp(uint backdrop)
    {
        if (_ramp is not { } ramp || ramp.Backdrop != backdrop) _ramp = ramp = (backdrop, CreateRamp(backdrop));
        return ramp.Ramp;
    }

    private static GradientBitmap.Ramp CreateRamp(uint backdrop) => new(
        new Vector2((float)AccentMark.GradientCentreX, (float)AccentMark.GradientCentreY),
        new Vector2((float)AccentMark.GradientRadiusX, (float)AccentMark.GradientRadiusY),
        [
            new(0, LayoutV2.FromArgb(AccentMark.GradientCentre(backdrop))),
            new((float)AccentMark.GradientClearAt, LayoutV2.FromArgb(LayoutColors.PageBackground)),
        ]);
}
