namespace Bale.Core.Layout;

/// <summary>A rating box's colours (ui-tokens.yaml colors.rating): <see cref="InkTo"/> equals <see cref="Ink"/> unless
/// the source's ink is a two-stop gradient.</summary>
public readonly record struct RatingColors(uint Fill, uint Ink, uint InkTo, uint Outline, double OutlineOpacity)
{
    public bool InkGradient => InkTo != Ink;
}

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

    // Text on artwork shadow (owner 12-08): a soft shadow plus a tight contact shadow, both black.
    public const uint ArtworkTextShadow = 0xFF000000;
    public const double ArtworkTextShadowOpacity = 0.25;
    public const double ArtworkTextShadowContactOpacity = 0.175;

    /// <summary>The sources with their own colours (colors.rating), every other source uses <c>other</c>.</summary>
    public static IReadOnlyList<string> RatingSources { get; } =
        ["imdb", "tmdb", "rt_critic", "rt_audience", "metacritic", "letterboxd", "trakt"];

    public const string OtherRatingSource = "other";

    /// <summary>colors.rating for a server source id; unknown ids get <c>other</c>.</summary>
    public static RatingColors Rating(string? source) => source switch
    {
        "imdb" => new(0xFFF5C518, 0xFF000000, 0xFF000000, 0xFF000000, 1),
        "tmdb" => new(0xFF0D253F, 0xFF90CEA1, 0xFF01B4E4, 0xFF01B4E4, 1),
        "rt_critic" or "rt_audience" => new(0xFFFA320A, 0xFFFFFFFF, 0xFFFFFFFF, 0xFFFFFFFF, 0.70),
        "metacritic" => new(0xFF66CC33, 0xFF000000, 0xFF000000, 0xFF000000, 1),
        "letterboxd" => new(0xFF14181C, 0xFFFF8000, 0xFF40BCF4, 0xFF40BCF4, 1),
        "trakt" => new(0xFFED1C24, 0xFFFFFFFF, 0xFFFFFFFF, 0xFFFFFFFF, 0.70),
        _ => new(0xFF2A2C31, 0xFFFFFFFF, 0xFFFFFFFF, 0xFFFFFFFF, 0.35),
    };

    /// <summary>The colours key a source id draws with: itself when known, else <c>other</c>.</summary>
    public static string RatingKey(string? source) =>
        source is not null && RatingSources.Contains(source) ? source : OtherRatingSource;
}
