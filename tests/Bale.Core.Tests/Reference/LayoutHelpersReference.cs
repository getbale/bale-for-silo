using System.Globalization;
using Bale.Core.Browse;
using Bale.Core.Layout;

namespace Bale.Core.Tests.Reference;

/// <summary>
/// Original C# implementations of the layout formula helpers before the Rust port (slice 12),
/// kept for differential testing against the Rust-backed wrappers.
/// </summary>
public static class AccentMarkReference
{
    private static readonly uint[] Surfaces = [LayoutColors.PageBackground, LayoutColors.PanelSurface, LayoutColors.DialogSurface];
    private const int Steps = 20;

    public static uint FromServerColor(string? value) => Derive(value, 3, includePills: false);
    public static uint TextFromServerColor(string? value) => Derive(value, 4.5, includePills: true);

    private static uint Derive(string? value, double minimumContrast, bool includePills)
    {
        uint accent = Parse(value) ?? LayoutColors.Accent;
        IEnumerable<uint> surfaces = Surfaces.SelectMany(surface =>
            new[] { surface, Mix(surface, accent, LayoutColors.AccentTintOpacity) });
        if (includePills)
        {
            surfaces = surfaces.Concat(new[] { LayoutColors.PageBackground, LayoutColors.PanelSurface }
                .SelectMany(surface => new[] { Mix(surface, LayoutColors.TextPrimary, 0.10),
                    Mix(surface, LayoutColors.TextPrimary, 0.20) }));
        }
        var grounds = surfaces.Select(Luminance).ToArray();
        for (int step = 0; step <= Steps; step++)
        {
            uint candidate = Mix(accent, LayoutColors.TextPrimary, (double)step / Steps);
            double luminance = Luminance(candidate);
            if (grounds.All(ground => (Math.Max(luminance, ground) + 0.05)
                / (Math.Min(luminance, ground) + 0.05) >= minimumContrast))
                return candidate;
        }
        return LayoutColors.TextPrimary;
    }

    public static uint? Parse(string? value)
    {
        if (value is not { Length: 4 or 7 } || value[0] != '#'
            || !uint.TryParse(value.AsSpan(1), NumberStyles.AllowHexSpecifier, CultureInfo.InvariantCulture, out uint rgb))
            return null;
        return value.Length == 7 ? 0xFF000000 | rgb
            : 0xFF000000 | ((rgb >> 8) & 0xF) * 0x110000 | ((rgb >> 4) & 0xF) * 0x1100 | (rgb & 0xF) * 0x11;
    }

    private static uint Mix(uint from, uint to, double amount)
    {
        uint Blend(int shift)
        {
            double start = (byte)(from >> shift);
            double end = (byte)(to >> shift);
            return (uint)Math.Round(start + (end - start) * amount) << shift;
        }
        return 0xFF000000 | Blend(16) | Blend(8) | Blend(0);
    }

    public static double Luminance(uint color)
    {
        double Linear(int shift)
        {
            double value = (byte)(color >> shift) / 255.0;
            return value <= 0.04045 ? value / 12.92 : Math.Pow((value + 0.055) / 1.055, 2.4);
        }
        return 0.2126 * Linear(16) + 0.7152 * Linear(8) + 0.0722 * Linear(0);
    }
}
