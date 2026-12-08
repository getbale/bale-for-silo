namespace Bale.Core.Layout;

/// <summary>The fixed inner stops and scroll-dependent edge opacity of a vertical list mask.</summary>
public readonly record struct VerticalListFade(double Depth, bool Top, bool Bottom)
{
    public static VerticalListFade Measure(double rowPitch, double viewport, double offset, double scrollableHeight) =>
        new(Math.Min(0.75 * rowPitch, viewport / 2), scrollableHeight > 0 && offset > 0, offset < scrollableHeight);

    /// <summary>Keep the ring inside the opaque area, retaining the preferred offset whenever it fits.</summary>
    public double FocusOffset(double preferred, double top, double bottom, double viewport, double scrollableHeight)
    {
        preferred = Math.Clamp(preferred, 0, scrollableHeight);
        if (scrollableHeight == 0) return 0;

        var firstOpaqueOffset = bottom - viewport + Depth;
        var lastOpaqueOffset = top - Depth;
        // At either endpoint the ramp on that edge is off, so those offsets can fit rows that
        // would sit in the ramp at every nearby offset.
        var startFits = top >= 0 && firstOpaqueOffset <= 0;
        var endFits = bottom <= scrollableHeight + viewport && lastOpaqueOffset >= scrollableHeight;
        if ((preferred == 0 && startFits) || (preferred == scrollableHeight && endFits)) return preferred;

        var lower = Math.Max(0, firstOpaqueOffset);
        var upper = Math.Min(scrollableHeight, lastOpaqueOffset);
        if (lower <= upper)
        {
            var inside = Math.Clamp(preferred, lower, upper);
            var distance = Math.Abs(inside - preferred);
            if (startFits && preferred <= distance) return 0;
            if (endFits && scrollableHeight - preferred <= distance) return scrollableHeight;
            return inside;
        }

        if (startFits && (!endFits || preferred <= scrollableHeight - preferred)) return 0;
        if (endFits) return scrollableHeight;

        // If the opaque span is shorter than the ring, give the ring the available room.
        var fullyVisible = Math.Clamp(bottom - viewport, 0, scrollableHeight);
        return Math.Clamp(preferred, fullyVisible, Math.Max(fullyVisible, Math.Min(scrollableHeight, top)));
    }
}
