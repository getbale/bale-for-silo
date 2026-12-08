using Windows.UI.Xaml.Controls;

namespace Bale.Xbox.Services;

/// <summary>
/// The one scroll owner of a grid page's rows (behavior-spec SC-1..3): every focus scroll slides with ScrollViewer's
/// own composition animation, and each new target is taken from the pending destination, not the in-flight offset,
/// so a fast run of moves never lands short. Used by <see cref="MediaGrid"/> and the Collections page.
/// </summary>
internal sealed class GridRowScroll
{
    private readonly ScrollViewer _scroller;

    public GridRowScroll(ScrollViewer scroller)
    {
        _scroller = scroller;
        scroller.ViewChanged += (_, e) =>
        {
            if (!e.IsIntermediate) Destination = null;
        };
    }

    /// <summary>Where the running slide ends; null when the view is at rest.</summary>
    public double? Destination { get; private set; }

    /// <summary>The destination when sliding, else the current offset.</summary>
    public double Anchor => Destination ?? _scroller.VerticalOffset;

    /// <summary>Slides to <paramref name="offset"/> unless it is within half a platform step of the anchor.</summary>
    public void To(double offset, bool animate = true)
    {
        if (System.Math.Abs(Anchor - offset) <= LayoutV2.Tokens.Platform.Step / 2) return;
        Destination = offset;
        if (!_scroller.ChangeView(null, offset, null, disableAnimation: !animate)) Destination = null;
    }
}
