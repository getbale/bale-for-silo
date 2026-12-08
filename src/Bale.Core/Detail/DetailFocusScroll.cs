namespace Bale.Core.Detail;

/// <summary>Where a supporting section settles when focus enters it on Detail or Request Detail (PM-Detail-Scroll).</summary>
public static class DetailFocusScroll
{
    /// <summary>
    /// The section's top (its heading) rests on <paramref name="restLine"/>, the first-row line where the first section
    /// sits on page entry; never centred (owner 12-08, deviation from TVDetailFocusScroll). A section taller than the
    /// space from that line to <paramref name="safeBottom"/> rests with its bottom on the safe bottom instead, but its top
    /// never goes above <paramref name="safeTop"/>. An unmeasured section uses the rest line. The target is computed from
    /// layout positions only, never from the current offset, and clamps to [0, <paramref name="maxOffset"/>].
    /// </summary>
    public static double Target(double sectionTop, double sectionHeight, double restLine, double safeTop,
        double safeBottom, double maxOffset)
    {
        var target = sectionTop - restLine;
        if (sectionHeight > safeBottom - restLine)
        {
            target = Math.Min(sectionTop + sectionHeight - safeBottom, sectionTop - safeTop);
        }

        return Math.Clamp(target, 0, Math.Max(0, maxOffset));
    }

    /// <summary>Room below the last section so it can reach the rest line on a page of <paramref name="viewport"/>.</summary>
    public static double BottomRoom(double viewport, double restLine, double minimum) =>
        Math.Max(minimum, viewport - restLine);
}
