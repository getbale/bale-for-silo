// The C# original of a grid's items for bale_ui.dll, before the Rust port (docs/rust-port.md, "Page data"), for differential
// tests only: RustGridItems.Json. RustLandingItems.Item is still what the items were made with.
using System.Text;
using System.Text.Json;
using Bale.Core.Browse;

namespace Bale.Core.Tests.Reference;

internal static class RustGridItemsReference
{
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
