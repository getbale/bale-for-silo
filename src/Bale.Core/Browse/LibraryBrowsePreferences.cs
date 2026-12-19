using System.Text;
using System.Text.Json;
using Bale.Core.Native;

namespace Bale.Core.Browse;

/// <summary>BrowsePrefsStore: preserve defaults ON; prefix is per-visit and must never be persisted.</summary>
public static class LibraryBrowsePreferences
{
    // Explicit JSON avoids runtime reflection under Native AOT and gives cursors a canonical query key.
    public static string Serialize(LibraryBrowseFilter filter)
    {
        using var stream = new MemoryStream();
        using (var writer = new Utf8JsonWriter(stream))
        {
            writer.WriteStartObject();
            writer.WriteString("sort", filter.Sort.Field);
            writer.WriteBoolean("descending", filter.Descending);
            writer.WriteBoolean("matchAll", filter.Facets.MatchAll);
            writer.WriteStartObject("facets");
            foreach (var pair in filter.Facets.Values.OrderBy(pair => pair.Key))
            {
                if (pair.Value.Count == 0) continue;
                writer.WriteStartArray(pair.Key.ToString());
                foreach (var value in pair.Value.Order(StringComparer.Ordinal)) writer.WriteStringValue(value);
                writer.WriteEndArray();
            }

            writer.WriteEndObject();
            writer.WriteEndObject();
        }

        return Encoding.UTF8.GetString(stream.ToArray());
    }

    public static LibraryBrowseFilter? Deserialize(string? json, string? mediaType)
    {
        if (string.IsNullOrWhiteSpace(json)) return null;
        try
        {
            using var document = JsonDocument.Parse(json);
            var root = document.RootElement;
            var field = root.GetProperty("sort").GetString();
            // a60dac2d0 "keep a restored phone sort the library doesn't list": a known field stays in use
            // (and listed); only a field this client doesn't know falls back to Date Added.
            var sort = LibrarySortOption.FromWire(field, mediaType) ?? LibrarySortOption.DateAdded;
            var selection = new LibraryFacetSelection { MatchAll = root.GetProperty("matchAll").GetBoolean() };
            var available = LibraryFacets.For(mediaType);
            foreach (var property in root.GetProperty("facets").EnumerateObject())
            {
                if (!Enum.TryParse<LibraryFacet>(property.Name, out var facet) || !available.Contains(facet)) continue;
                foreach (var value in property.Value.EnumerateArray())
                {
                    if (value.GetString() is { Length: > 0 } text && !selection.Selected(facet).Contains(text)) selection = selection.Toggle(facet, text);
                }
            }

            return new LibraryBrowseFilter { Sort = sort, Descending = root.GetProperty("descending").GetBoolean(), Facets = selection };
        }
        catch (Exception error) when (error is JsonException or InvalidOperationException or KeyNotFoundException)
        {
            return null;
        }
    }
}
