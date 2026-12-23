using System.Text.Json;
using Bale.Core.Native;

namespace Bale.Core.Browse;

public enum CardOverlayPosition { TopLeft, BottomLeft, BottomRight, LeftEdge, RightEdge }
public enum CardOverlayPreset { Minimal, Classic, Vibrant, Pill, Square, Plate, Band }

public sealed record CardOverlayValue(string Label, string? Key = null, string? SourceMark = null, string? Score = null,
    string? Accent = null);
public sealed record CardOverlayBadge(string Id, CardOverlayPosition Position, string Label, string? Accent,
    bool? ShowIcon, string? IconImage, string? ReplacementImage, string? SourceMark);
public sealed record CardOverlayImage(string Ref, int Width, int Height);
public sealed record CardOverlayStyle(double? Size, string? Shape, string? Background, string? TextColor,
    string? BorderColor, double? BorderWidth, int? Weight, bool? Uppercase, bool? Shadow);

/// <summary>Read-only interpretation of the Silo card-overlays setting (including its legacy flat form).</summary>
public sealed class CardOverlayPreferences
{
    private readonly Dictionary<string, CardOverlayItemConfigDto> _items;
    private readonly string[] _order;

    public static CardOverlayPreferences Default { get; } = FromResponses(default, default);

    private CardOverlayPreferences(CardOverlayPreferencesDto native, bool enabled, string source, string? sourceDocument, CardOverlayPreset preset,
        CardOverlayStyle? style, Dictionary<string, CardOverlayItemConfigDto> items, string[] order,
        IReadOnlyDictionary<string, CardOverlayImage> images)
    {
        Native = native;
        Enabled = enabled;
        Source = source;
        SourceDocument = sourceDocument;
        Preset = preset;
        Style = style;
        _items = items;
        _order = order;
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

    public static CardOverlayPreferences FromResponses(JsonElement effective, JsonElement config) =>
        Of(BaleCoreCardOverlay.FromResponses(effective, config));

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
            dto.Items,
            dto.Order,
            images);
    }

    public IReadOnlyList<CardOverlayBadge> Resolve(IReadOnlyDictionary<string, CardOverlayValue> values)
    {
        if (!Enabled || values.Count == 0) return [];
        return BaleCoreCardOverlay.Resolve(Enabled, Preset, _items, _order, values);
    }
}
