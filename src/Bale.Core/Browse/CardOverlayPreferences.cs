using Bale.Core.Native;

namespace Bale.Core.Browse;

public enum CardOverlayPreset { Minimal, Classic, Vibrant, Pill, Square, Plate, Band }

public sealed record CardOverlayImage(string Ref, int Width, int Height);
public sealed record CardOverlayStyle(double? Size, string? Shape, string? Background, string? TextColor,
    string? BorderColor, double? BorderWidth, int? Weight, bool? Uppercase, bool? Shadow);

/// <summary>
/// Read-only interpretation of the Silo card-overlays setting (including its legacy flat form), which the pages hand to Rust:
/// it chooses a card's badges and their colours (native/bale-core/src/catalog/badges.rs).
/// </summary>
public sealed class CardOverlayPreferences
{
    /// <summary>A server without the setting, and a viewer who chose nothing.</summary>
    public static CardOverlayPreferences Default { get; } = Of(BaleCoreCardOverlay.FromResponses(default, default));

    private CardOverlayPreferences(CardOverlayPreferencesDto native, bool enabled, string source, string? sourceDocument, CardOverlayPreset preset,
        CardOverlayStyle? style, IReadOnlyDictionary<string, CardOverlayImage> images)
    {
        Native = native;
        Enabled = enabled;
        Source = source;
        SourceDocument = sourceDocument;
        Preset = preset;
        Style = style;
        Images = images;
    }

    /// <summary>The same preferences as Rust reads them (<see cref="PageLandingOptions"/>).</summary>
    internal CardOverlayPreferencesDto Native { get; }
    public bool Enabled { get; }
    public string Source { get; }
    public string? SourceDocument { get; }
    public CardOverlayPreset Preset { get; }
    public CardOverlayStyle? Style { get; }
    public IReadOnlyDictionary<string, CardOverlayImage> Images { get; }

    internal static CardOverlayPreferences Of(CardOverlayPreferencesDto dto)
    {
        var images = new Dictionary<string, CardOverlayImage>(dto.Images.Count, StringComparer.Ordinal);
        foreach (var (key, value) in dto.Images)
            images[key] = value.ToManaged();

        return new(
            dto,
            dto.Enabled,
            dto.Source,
            dto.SourceDocument,
            BaleCoreCardOverlay.ParsePreset(dto.Preset),
            dto.Style?.ToManaged(),
            images);
    }
}
