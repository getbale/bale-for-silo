// The C# original of a card and its badges for bale_ui.dll, before the Rust port (docs/rust-port.md, "Page data"), for
// differential tests only: the grids', the landings', the title page's and Request Detail's references draw their cards with it.
using System.Text.Json;
using Bale.Core.Browse;

namespace Bale.Core.Tests.Reference;

/// <summary>A badge as bale_ui.dll draws it: resolved text (uppercased if the style says so) and colours (0xAARRGGBB).</summary>
internal sealed record RustGridBadge(CardOverlayPosition Position, string Text, uint Fill, uint Ink, uint Edge);

/// <summary>One card as bale_ui.dll reads it.</summary>
internal sealed record RustGridItem(string Id, string Title, string Name, string? Picture, double? Progress, bool Watched,
    int? EpisodesLeft, IReadOnlyList<RustGridBadge> Badges);

/// <summary>The JSON of such a card and of its badges.</summary>
internal static class RustGridItems
{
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
