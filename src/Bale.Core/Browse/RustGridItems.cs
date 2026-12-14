using System.Text;
using System.Text.Json;

namespace Bale.Core.Browse;

/// <summary>A badge as bale_ui.dll's grid draws it: resolved text (uppercased if the style says so) and colours.</summary>
public sealed record RustGridBadge(CardOverlayPosition Position, string Text, uint Fill, uint Ink, uint Edge);

/// <summary>One card of bale_ui.dll's grid page (native/bale-ui-ffi, `bale_ui_grid_set_items`).</summary>
public sealed record RustGridItem(string Id, string Title, string Name, string? Picture, double? Progress, bool Watched,
    int? EpisodesLeft, IReadOnlyList<RustGridBadge> Badges)
{
    /// <summary>The card's shelf: an index into the sections <see cref="RustGridItems.Json"/> is given.</summary>
    public int Section { get; init; }
}

/// <summary>
/// The JSON of bale_ui.dll's grid items: what the XAML MediaCard shows of a <see cref="MediaCard"/>, for the Rust grid
/// page (debug switch rust-grid). The picture key is the card's content id; the host maps it back to the image URL.
/// </summary>
public static class RustGridItems
{
    /// <summary>A poster card's face as the XAML card shows it: progress when started, the watch-status corner.</summary>
    public static RustGridItem From(MediaCard card, IReadOnlyList<RustGridBadge> badges) => new(
        card.ContentId, card.Title, card.Title, card.ImageUrl is null ? null : card.ContentId,
        card.Progress is > 0 ? Math.Min(1, card.Progress.Value) : null, card.Flags.Played,
        !card.Flags.Played && card.EpisodesLeft is > 0 ? card.EpisodesLeft : null, badges);

    /// <summary>Colours as bale_ui.dll reads them: 0xAARRGGBB.</summary>
    public static uint Argb(CardOverlayColor color) =>
        (uint)color.A << 24 | (uint)color.R << 16 | (uint)color.G << 8 | color.B;

    /// <summary>The badge text as drawn: the source mark before the label (not on Plate), uppercased if the style says so.</summary>
    public static string BadgeText(CardOverlayBadge badge, CardOverlayPreset preset, bool uppercase)
    {
        var label = badge.IconImage is not null && badge.SourceMark is not null && preset != CardOverlayPreset.Plate
            ? badge.SourceMark + " " + badge.Label : badge.Label;
        return uppercase ? label.ToUpperInvariant() : label;
    }

    /// <summary>
    /// `{"badge_style": ..., "items": [...], "sections": [...]}`; <paramref name="metrics"/> null when the page shows no
    /// badges; <paramref name="sections"/> the shelves' names (null: the unnamed shelf), or null for a page without.
    /// </summary>
    public static string Json(IEnumerable<RustGridItem> items, CardOverlayMetrics? metrics, CardOverlayPreset preset,
        IReadOnlyList<string?>? sections = null)
    {
        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream))
        {
            json.WriteStartObject();
            WriteStyle(json, metrics, preset);
            json.WriteStartArray("items");
            foreach (var item in items)
            {
                json.WriteStartObject();
                WriteItem(json, item);
                json.WriteEndObject();
            }
            json.WriteEndArray();
            if (sections is not null)
            {
                json.WriteStartArray("sections");
                foreach (var name in sections)
                {
                    if (name is null) json.WriteNullValue();
                    else json.WriteStringValue(name);
                }
                json.WriteEndArray();
            }
            json.WriteEndObject();
        }
        return Encoding.UTF8.GetString(stream.ToArray());
    }

    /// <summary>`"badge_style": {...} | null`.</summary>
    internal static void WriteStyle(Utf8JsonWriter json, CardOverlayMetrics? metrics, CardOverlayPreset preset)
    {
        json.WritePropertyName("badge_style");
        if (metrics is { } m)
        {
            json.WriteStartObject();
            json.WriteBoolean("band", preset == CardOverlayPreset.Band);
            json.WriteBoolean("flush_edges", preset is not (CardOverlayPreset.Minimal or CardOverlayPreset.Band));
            json.WriteNumber("font_size", m.FontSize);
            json.WriteNumber("weight", m.Weight);
            // XAML's CharacterSpacing is in thousandths of an em.
            json.WriteNumber("tracking", m.Tracking * m.FontSize / 1000);
            json.WriteNumber("height", m.Height);
            json.WriteNumber("pad_x", m.PaddingInline);
            json.WriteNumber("pad_y", m.PaddingBlock);
            json.WriteNumber("border", m.Border);
            json.WriteNumber("radius", m.Radius);
            json.WriteNumber("gap", m.StackGap);
            json.WriteNumber("inset", m.EdgeInset);
            json.WriteNumber("status_reserve", m.StatusReserve);
            json.WriteNumber("scale", m.Scale);
            json.WriteEndObject();
        }
        else
        {
            json.WriteNullValue();
        }
    }

    /// <summary>An item's fields, inside an object the caller opened.</summary>
    internal static void WriteItem(Utf8JsonWriter json, RustGridItem item, Func<string, string>? pictureKey = null)
    {
        json.WriteString("id", item.Id);
        json.WriteString("title", item.Title);
        json.WriteString("name", item.Name);
        if (item.Picture is { } picture) json.WriteString("picture", pictureKey?.Invoke(picture) ?? picture);
        else json.WriteNull("picture");
        if (item.Progress is { } progress) json.WriteNumber("progress", progress);
        else json.WriteNull("progress");
        json.WriteBoolean("watched", item.Watched);
        if (item.Section != 0) json.WriteNumber("section", item.Section);
        if (item.EpisodesLeft is { } left) json.WriteNumber("episodes_left", left);
        else json.WriteNull("episodes_left");
        json.WriteStartArray("badges");
        foreach (var badge in item.Badges)
        {
            json.WriteStartObject();
            json.WriteString("position", badge.Position switch
            {
                CardOverlayPosition.TopLeft => "top_left",
                CardOverlayPosition.BottomLeft => "bottom_left",
                CardOverlayPosition.BottomRight => "bottom_right",
                CardOverlayPosition.LeftEdge => "left_edge",
                _ => "right_edge",
            });
            json.WriteString("text", badge.Text);
            json.WriteNumber("fill", badge.Fill);
            json.WriteNumber("ink", badge.Ink);
            json.WriteNumber("edge", badge.Edge);
            json.WriteEndObject();
        }
        json.WriteEndArray();
    }
}
