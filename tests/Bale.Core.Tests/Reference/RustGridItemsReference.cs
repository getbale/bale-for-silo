// The C# originals of a grid's items for bale_ui.dll, before the Rust port (docs/rust-port.md, "Page data"), for differential
// tests only: RustGridItems.Json, BadgeText and Argb, and RustLandingItems.Item, which made the cards of every page. What
// writes one card is RustGridItems.cs's.
using System.Text;
using System.Text.Json;
using Bale.Core.Browse;

namespace Bale.Core.Tests.Reference;

internal static class RustGridItemsReference
{
    /// <summary>A poster card's face as the XAML card showed it: progress when started, the watch-status corner.</summary>
    public static RustGridItem Item(MediaCard card, IReadOnlyList<RustGridBadge> badges) => new(
        card.ContentId, card.Title, card.Title, card.ImageUrl?.ToString(),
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
    /// badges. <paramref name="sections"/>: the shelves' names (null: the unnamed shelf) and each item's shelf, or null for a page
    /// without.
    /// </summary>
    public static string Json(IReadOnlyList<RustGridItem> items, CardOverlayMetrics? metrics, CardOverlayPreset preset,
        (IReadOnlyList<string?> Names, IReadOnlyList<int> Shelf)? sections = null)
    {
        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream))
        {
            json.WriteStartObject();
            RustGridItems.WriteStyle(json, metrics, preset);
            json.WriteStartArray("items");
            for (var i = 0; i < items.Count; i++)
            {
                json.WriteStartObject();
                RustGridItems.WriteItem(json, items[i]);
                if (sections?.Shelf[i] is > 0 and var shelf) json.WriteNumber("section", shelf);
                json.WriteEndObject();
            }
            json.WriteEndArray();
            if (sections is { Names: var names })
            {
                json.WriteStartArray("sections");
                foreach (var name in names)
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
}
