namespace Bale.Core.Layout;

/// <summary>The locally selected profile accent and the two palettes from UI spec B.2.8.</summary>
public static class SettingsAccent
{
    public static string Resolve(string? profileOverride, string? serverAccent) =>
        Normalize(profileOverride) ?? Normalize(serverAccent) ?? $"#{LayoutColors.Accent & 0xFFFFFF:X6}";

    public static string? Normalize(string? value) =>
        AccentMark.Parse(value) is { } color ? $"#{color & 0xFFFFFF:X6}" : null;
}
