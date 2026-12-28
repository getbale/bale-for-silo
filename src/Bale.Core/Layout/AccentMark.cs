using Bale.Core.Native;

namespace Bale.Core.Layout;

/// <summary>Derives the 3:1 non-text accent mark from the server color (UI spec §2.2).</summary>
public static class AccentMark
{
    public static uint FromServerColor(string? value) => BaleCoreLayout.AccentFromServerColor(value);

    /// <summary>Derives accent text against every surface and pill fill it can sit on.</summary>
    public static uint TextFromServerColor(string? value) => BaleCoreLayout.AccentTextFromServerColor(value);

    /// <summary>Derives the accent backdrop: the hue kept, dimmed until white text on it reads (4.5:1).</summary>
    public static uint BackdropFromServerColor(string? value) => BaleCoreLayout.AccentBackdropFromServerColor(value);

    internal static uint? Parse(string? value) => BaleCoreLayout.AccentParse(value);
}
