namespace Bale.Core.Layout;

/// <summary>Shared palette as ARGB values and scrim/fill opacities from docs/ui/ui-spec.md.</summary>
public static class LayoutColors
{
    public const uint PageBackground = 0xFF0C0D10;
    public const uint TextPrimary = 0xFFFFFFFF;
    public const uint TextSecondary = 0xFFD6D6D6;
    public const uint TextTertiary = 0xFFC8CCD2;
    public const uint TextQuaternary = 0xFF8A8E96;
    public const uint Accent = 0xFF2BB3E8;
    public static uint AccentText => Accent;
    public const double AccentTintOpacity = 0.20;
    public const double AzScrimOpacity = 0.85;
    public const uint DestructiveOnLight = 0xFFD22F3F;
    public const uint DestructiveOnDark = 0xFFFF6B78;
    public const uint DialogSurface = 0xFF1B1D22;
    public const uint PanelSurface = 0xFF1C1E23;
    public const uint FloatingSurfaceShadow = 0xFF000000;
    public const uint FillOnDark = TextPrimary;
    public const uint FocusedFill = TextPrimary;
    public const uint FocusedText = 0xFF111111;
    public const uint FocusRing = TextPrimary;
    public const uint ProgressTint = 0xFFC9CCD2;
    public const uint Scrim = 0xFF000000;

    /// <summary>The v2 landing card title, whether static or scrolling (ui-layout-gen.py cards()).</summary>
    public static uint CardCaption(bool focused) => focused ? TextPrimary : TextTertiary;

    public const double RestFillOpacity = 0.06;
    public const double PillFillOpacity = 0.10;
    public const double PillSelectedOpacity = 0.20;
    public const double SeasonUnwatchedOpacity = 0.45;
    public const double PillLabelOpacity = 0.60;
    public const double SelectedTabFillOpacity = 0.14;

    public const uint TopBarPill = 0xFF2A2C31;
    public const double TopBarPillRestOpacity = 0.35;
    public const double TopBarPillFocusedOpacity = 0.70;
    public const double TopBarCurrentPillRestOpacity = 0.45;
    public const double TopBarCurrentPillFocusedOpacity = 0.90;
    public const uint TopBarLabel = TextPrimary;
    public const double TopBarOtherLabelRestOpacity = 0.35;
    public const double TopBarOtherLabelFocusedOpacity = 1;
    public const uint TopBarCursor = FocusRing;
    public const uint TopBarWordmark = TextPrimary;
    public const uint TopBarWordmarkShadow = 0xFF000000;
    public const double TopBarWordmarkShadowOpacity = 0.35;

    public const double DialogScrimOpacity = 0.62;
    public const double MenuScrimOpacity = 0.40;
    public const double FloatingSurfaceShadowOpacity = 0.50;
    // Edge fade (ui-spec §2.3 rule 4): opaque on the safe line, linear to 0 at the screen edge it faces (EdgeFadeMask).
    public const double EdgeFadeOpaqueOpacity = 1;
    public const double EdgeFadeClearOpacity = 0;
    public const double BackdropMiddleScrimOpacity = 0.60;
    public const double BackdropFirstRowScrimOpacity = 0.85;
}
