namespace Bale.Xbox.Services;

/// <summary>The focus envelopes for the shared card treatment and the detail variants.</summary>
public enum RailFocusVisual
{
    Card,
    Episode,
    Trailer,
}

/// <summary>Viewport geometry only. Kept free of XAML types so the padding contract can be tested on Linux.</summary>
internal static class CardRailMetrics
{
    // TVCardFocusStyle.swift:5,71,150–153. Keep the C# transforms and rail envelopes on the same scale.
    public const float ArtScale = 1.05f;
    public const float TrailerScale = 1f;
    public const double GlowOutset = 6;
    // 196 epx artwork grows 4.9 epx per side at 1.05; the scaled glow must also fit the 10 epx breathing room.
    public const double HomeLandscapeGlowOutset = 4.5;
    public const double SafetyMargin = 1;
    // A grid card's minimum headroom: Headroom() of the tallest grid card on the 960x540 canvas (130x195 epx and
    // below need 13), so every grid has the same 13 epx above its art and header gaps subtract one known value.
    public const double GridTopInset = 13;
    // TVCardFocusStyle.swift:107 (8 pt = 4 epx): visible space kept between focused artwork and its caption.
    public const double FocusedCaptionClearance = 4;

    /// <summary>TVCardFocusStyle.swift:76-78,213: downward shift that keeps a focused caption clear of scaled art.</summary>
    public static double CaptionFocusDrop(double artHeight, float artScale, double captionSpacing)
    {
        if (artHeight <= 0 || artScale <= 1f) return 0;
        var overhang = (artScale - 1d) / 2d * artHeight;
        return Math.Max(0, overhang + FocusedCaptionClearance - captionSpacing);
    }

    public static double Headroom(double size, RailFocusVisual visual = RailFocusVisual.Card)
    {
        // The 2px poster ring starts at -3; its glow reaches -6. Both scale with the art.
        // Episode/trailer borders are entirely inside.
        var (scale, outset) = visual switch
        {
            RailFocusVisual.Episode => (ArtScale, 0d),
            RailFocusVisual.Trailer => (TrailerScale, 0d),
            _ => (ArtScale, GlowOutset),
        };
        return Math.Ceiling(size * (scale - 1) / 2 + outset * scale + SafetyMargin);
    }

    public static (RailInsets Padding, RailInsets Margin) Layout(double width, double height, RailInsets inset,
        RailFocusVisual visual = RailFocusVisual.Card)
    {
        var horizontal = Headroom(width, visual);
        var vertical = Headroom(height, visual);
        var padding = new RailInsets(Math.Max(inset.Left, horizontal), Math.Max(inset.Top, vertical),
            Math.Max(inset.Right, horizontal), Math.Max(inset.Bottom, vertical));
        // Expand the viewport into the existing header/row gaps, not the art's resting position.
        // Never compensate horizontally: that would put the end card's zoom outside the page clip.
        var margin = new RailInsets(0, inset.Top - padding.Top, 0, inset.Bottom - padding.Bottom);
        return (padding, margin);
    }
}

internal readonly record struct RailInsets(double Left, double Top, double Right, double Bottom);
