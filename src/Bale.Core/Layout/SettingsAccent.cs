namespace Bale.Core.Layout;

/// <summary>The locally selected profile accent and the two palettes from UI spec B.2.8.</summary>
public static class SettingsAccent
{
    public static IReadOnlyList<string> Presets { get; } = Array.AsReadOnly(new[]
    {
        "#4F46E5", "#0EA5E9", "#10B981", "#F59E0B", "#EF4444", "#EC4899", "#8B5CF6", "#64748B",
    });

    public static IReadOnlyList<string> Custom { get; } = Array.AsReadOnly(new[]
    {
        "#F87171", "#EF4444", "#DC2626", "#FB923C", "#F97316", "#EA580C", "#FBBF24", "#F59E0B", "#D97706",
        "#FACC15", "#EAB308", "#CA8A04", "#A3E635", "#84CC16", "#65A30D", "#4ADE80", "#22C55E", "#16A34A",
        "#2DD4BF", "#14B8A6", "#0D9488", "#22D3EE", "#06B6D4", "#0891B2", "#60A5FA", "#3B82F6", "#2563EB",
        "#818CF8", "#6366F1", "#4F46E5", "#C084FC", "#A855F7", "#9333EA", "#F472B6", "#EC4899", "#DB2777",
    });

    public const int ShadeCount = 3;

    public static string Resolve(string? profileOverride, string? serverAccent) =>
        Normalize(profileOverride) ?? Normalize(serverAccent) ?? $"#{LayoutColors.Accent & 0xFFFFFF:X6}";

    public static string? Normalize(string? value) =>
        AccentMark.Parse(value) is { } color ? $"#{color & 0xFFFFFF:X6}" : null;

    public static int SelectedSwatch(string? value)
    {
        if (Normalize(value) is not { } accent) return 0;
        var preset = IndexOf(Presets, accent);
        return preset < 0 ? Presets.Count + 1 : preset + 1;
    }

    public static int CustomFocus(string? value)
    {
        var index = IndexOf(Custom, Normalize(value));
        return index < 0 ? ShadeCount / 2 : index;
    }

    public static int MoveCustom(int index, int hueStep, int shadeStep)
    {
        int hue = Math.Clamp(index / ShadeCount + hueStep, 0, Custom.Count / ShadeCount - 1);
        int shade = Math.Clamp(index % ShadeCount + shadeStep, 0, ShadeCount - 1);
        return hue * ShadeCount + shade;
    }

    private static int IndexOf(IReadOnlyList<string> values, string? value)
    {
        for (int i = 0; i < values.Count; i++)
            if (values[i] == value) return i;
        return -1;
    }
}
