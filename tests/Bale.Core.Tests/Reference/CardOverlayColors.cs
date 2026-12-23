// A copy of src/Bale.Xbox/Controls/CardOverlayColors.cs, which this project can't reference, for differential tests only.
using Bale.Core.Browse;

namespace Bale.Core.Tests.Reference;

/// <summary>
/// The colours of Silo's card badges for a preset and the server's style, which the Rust pages hand to bale_ui with each
/// card's badges.
/// </summary>
internal static class CardOverlayColors
{
    private static readonly CardOverlayColor White = new(255, 255, 255);

    internal static (CardOverlayColor Fill, CardOverlayColor Text, CardOverlayColor Border) ColorsFor(
        CardOverlayPreferences prefs, CardOverlayBadge badge)
    {
        var accent = CardOverlayColor.Parse(badge.Accent);
        var tintFill = prefs.Preset is CardOverlayPreset.Classic or CardOverlayPreset.Pill or CardOverlayPreset.Vibrant;
        var tintBorder = prefs.Preset is CardOverlayPreset.Square or CardOverlayPreset.Plate;
        var tintText = prefs.Preset is CardOverlayPreset.Minimal or CardOverlayPreset.Square or CardOverlayPreset.Band;
        var fill = prefs.Preset switch
        {
            CardOverlayPreset.Minimal or CardOverlayPreset.Band => default,
            CardOverlayPreset.Vibrant => accent ?? new(220, 220, 220, 242),
            CardOverlayPreset.Pill => accent is { } pill ? new CardOverlayColor(20, 20, 30, 179).Tint(pill, 0.20) : new(20, 20, 30, 179),
            CardOverlayPreset.Square => new(0, 0, 0, 204),
            CardOverlayPreset.Plate => new(0, 0, 0, 184),
            _ => accent is { } classic ? new CardOverlayColor(0, 0, 0, 153).Tint(classic, 0.28) : new(0, 0, 0, 153),
        };
        var text = tintText && accent is { } type ? type : prefs.Preset == CardOverlayPreset.Vibrant ? fill.ReadableText
            : prefs.Preset == CardOverlayPreset.Minimal ? new(255, 255, 255, 217) : White;
        var outline = tintBorder && accent is { } edge
            ? prefs.Preset == CardOverlayPreset.Plate ? default(CardOverlayColor).Tint(edge, 0.45) : edge
            : new CardOverlayColor(255, 255, 255, prefs.Preset == CardOverlayPreset.Plate ? (byte)26 : (byte)38);

        var customFill = CardOverlayColor.Parse(prefs.Style?.Background);
        var solid = customFill is { A: >= 128 };
        var accentText = accent is { } color && prefs.Preset is CardOverlayPreset.Minimal or CardOverlayPreset.Band
            && (!solid || color.Contrast(customFill!.Value) >= 3);
        if (customFill is { } background)
        {
            fill = accent is { } tint && (tintFill || tintText && !accentText && !tintBorder)
                ? background.Tint(tint, 0.30) : background;
        }
        if (!accentText)
            text = CardOverlayColor.Parse(prefs.Style?.TextColor) ?? (solid ? customFill!.Value.ReadableText
                : tintFill && customFill is not null ? White : text);
        if (!(tintBorder && accent is not null))
            outline = CardOverlayColor.Parse(prefs.Style?.BorderColor) ?? outline;
        return (fill, text, outline);
    }
}
