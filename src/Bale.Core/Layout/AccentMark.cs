using Bale.Core.Native;

namespace Bale.Core.Layout;

/// <summary>Derives the 3:1 non-text accent mark from the server color (UI spec §2.2).</summary>
public static class AccentMark
{
    // ui-tokens.md §2.2, Accent gradient (owner 12-10): fractions of the screen's width and height, and of the radius.
    public const double GradientOpacity = 0.40;
    public const double GradientCentreX = 0.30;
    public const double GradientCentreY = 0.10;
    public const double GradientRadiusX = 1.20;
    public const double GradientRadiusY = 0.90;
    public const double GradientClearAt = 0.70;

    public static uint FromServerColor(string? value) => BaleCoreLayout.AccentFromServerColor(value);

    /// <summary>Derives accent text against every surface and pill fill it can sit on.</summary>
    public static uint TextFromServerColor(string? value) => BaleCoreLayout.AccentTextFromServerColor(value);

    /// <summary>Derives the accent backdrop: the hue kept, dimmed until white text on it reads (4.5:1).</summary>
    public static uint BackdropFromServerColor(string? value) => BaleCoreLayout.AccentBackdropFromServerColor(value);

    /// <summary>The accent gradient's colour at its centre: the backdrop at its opacity over the page background.</summary>
    public static uint GradientCentre(uint backdrop)
    {
        uint Blend(int shift)
        {
            double page = (byte)(LayoutColors.PageBackground >> shift);
            return (uint)Math.Round(page + ((byte)(backdrop >> shift) - page) * GradientOpacity) << shift;
        }
        return 0xFF000000 | Blend(16) | Blend(8) | Blend(0);
    }

    /// <summary>colors.accent.ink: the light or dark ink that reads better on the accent, black when neither reaches 4.5:1.</summary>
    public static uint InkOn(uint mark)
    {
        const uint light = 0xFFFFFFFF, dark = 0xFF141417, fallback = 0xFF000000;
        double onLight = Contrast(light, mark), onDark = Contrast(dark, mark);
        if (Math.Max(onLight, onDark) < 4.5) return fallback;
        return onLight >= onDark ? light : dark;

        static double Contrast(uint a, uint b)
        {
            double x = Luminance(a), y = Luminance(b);
            return (Math.Max(x, y) + 0.05) / (Math.Min(x, y) + 0.05);
        }

        static double Luminance(uint color)
        {
            double Channel(int shift)
            {
                var value = (byte)(color >> shift) / 255.0;
                return value <= 0.04045 ? value / 12.92 : Math.Pow((value + 0.055) / 1.055, 2.4);
            }
            return 0.2126 * Channel(16) + 0.7152 * Channel(8) + 0.0722 * Channel(0);
        }
    }

    internal static uint? Parse(string? value) => BaleCoreLayout.AccentParse(value);
}
