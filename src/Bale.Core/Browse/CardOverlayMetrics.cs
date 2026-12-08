using Bale.Core.Native;

namespace Bale.Core.Browse;

/// <summary>Card-relative web preset metrics, measured in effective pixels for the target card.</summary>
public readonly record struct CardOverlayMetrics(double Scale, double FontSize, double PaddingInline, double PaddingBlock,
    double Border, double Radius, double StackGap, double IconSize, double IconGap, int Weight, int Tracking,
    bool Uppercase, bool BoxShadow, bool TextShadow)
{
    public const double ReferenceWidth = 185;
    public double EdgeInset => 8 * Scale;
    public double StatusSize => 22 * Scale;
    public double Height => FontSize + 2 * (PaddingBlock + Border);
    public double StatusReserve => StatusSize + EdgeInset;

    // Plus Jakarta Sans, the bundled badge font (src/Bale.Xbox/Assets/Fonts/PlusJakartaSans.ttf), in font units from its
    // head, hhea and OS/2 tables (USE_TYPO_METRICS is set and typo = hhea); LayoutTokensTests reads the file and checks
    // them. The variable font's MVAR varies only the x-height and strikeout, so these hold for every weight.
    public const int JakartaUnitsPerEm = 1000;
    public const int JakartaAscentUnits = 1038;
    public const int JakartaDescentUnits = 222; // as a positive value
    public const int JakartaCapHeightUnits = 745;

    // ui-spec §2.3 rule 5, "caps centred": the label keeps its normal line box (ascent + descent) and is pulled into the
    // FontSize-tall text box by these margins, so the capitals' middle (half the cap height above the baseline) sits on
    // the box's middle. Negative: the line box is taller than the text box.
    public double TextMarginTop =>
        FontSize * (0.5 - (JakartaAscentUnits - JakartaCapHeightUnits / 2.0) / JakartaUnitsPerEm);
    public double TextMarginBottom =>
        FontSize * (1 - (double)(JakartaAscentUnits + JakartaDescentUnits) / JakartaUnitsPerEm) - TextMarginTop;

    public static CardOverlayMetrics Measure(CardOverlayPreset preset, CardOverlayStyle? style, double cardWidth,
        bool wide, double referencePosterWidth, double rasterScale) =>
        BaleCoreCardOverlay.MeasureMetrics(preset, style, cardWidth, wide, referencePosterWidth, rasterScale);
}

public readonly record struct CardOverlayColor(byte R, byte G, byte B, byte A = 255)
{
    public static CardOverlayColor? Parse(string? hex) => BaleCoreCardOverlay.ParseColor(hex);

    // CSS color-mix(in srgb, ...) interpolates the premultiplied channels.
    public CardOverlayColor Tint(CardOverlayColor accent, double share) =>
        BaleCoreCardOverlay.TintColor(this, accent, share);

    public double Contrast(CardOverlayColor other) => BaleCoreCardOverlay.ColorContrast(this, other);

    public CardOverlayColor ReadableText => BaleCoreCardOverlay.ReadableTextColor(this);
}
