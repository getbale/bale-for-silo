using System.Globalization;
using System.Text;
using System.Text.Json;
using Bale.Core.Native;
using Microsoft.Kiota.Abstractions.Serialization;

namespace Bale.Core.Settings.HomeSections;

/// <summary>
/// A section's recipe <c>config</c> as canonical JSON (keys sorted, <c>filter_library_ids</c> sorted and unique), so two
/// configs compare by value (silo-apple HomeSectionsEditorModel.normalizedRecipeConfig/matchesRecipe). The keys belong
/// to each recipe, so they are carried through untouched, never renamed. Null means no config was saved; "{}" is an
/// explicitly empty one (SectionOverrideWrite.config). The canonical form is made in native/bale-core
/// (home_sections/config.rs); the Kiota values are converted here.
/// </summary>
public static class SectionConfig
{
    /// <summary>A Kiota additional-data bag (primitives or <see cref="UntypedNode"/> values) as canonical JSON.</summary>
    public static string? FromWire(IDictionary<string, object>? data) => Canonical(WireJson(data));

    /// <summary>The bag as JSON, still to be made canonical (a list of them in one call).</summary>
    internal static string? WireJson(IDictionary<string, object>? data)
    {
        if (data is null) return null;
        using var stream = new MemoryStream();
        using (var writer = new Utf8JsonWriter(stream))
        {
            writer.WriteStartObject();
            foreach (var (key, value) in data.OrderBy(pair => pair.Key, StringComparer.Ordinal))
            {
                writer.WritePropertyName(key);
                WriteValue(writer, value);
            }
            writer.WriteEndObject();
        }
        return Encoding.UTF8.GetString(stream.ToArray());
    }

    /// <summary>Canonical JSON back to Kiota values for a write; null stays omitted.</summary>
    public static Dictionary<string, object>? ToWire(string? json)
    {
        if (json is null) return null;
        using var document = JsonDocument.Parse(json);
        return document.RootElement.EnumerateObject().ToDictionary(property => property.Name, property => (object)Node(property.Value),
            StringComparer.Ordinal);
    }

    /// <summary>Sorted keys and a sorted, de-duplicated integer <c>filter_library_ids</c>; null for null or blank input.</summary>
    public static string? Canonical(string? json) => CanonicalAll([json])[0];

    /// <summary><see cref="Canonical"/> for a whole list at once.</summary>
    internal static IReadOnlyList<string?> CanonicalAll(IReadOnlyList<string?> configs) => BaleCoreHomeSections.Canonical(configs);

    /// <summary>A config holding one string member.</summary>
    public static string Single(string key, string value) => BaleCoreHomeSections.SingleConfig(key, value);

    /// <summary>A string member of the config, or null.</summary>
    public static string? String(string? json, string key) => BaleCoreHomeSections.ConfigString(json, key);

    private static void WriteValue(Utf8JsonWriter writer, object? value)
    {
        switch (value)
        {
            case null or UntypedNull: writer.WriteNullValue(); break;
            case UntypedObject node:
                writer.WriteStartObject();
                foreach (var (key, item) in node.GetValue())
                {
                    writer.WritePropertyName(key);
                    WriteValue(writer, item);
                }
                writer.WriteEndObject();
                break;
            case UntypedArray node:
                writer.WriteStartArray();
                foreach (var item in node.GetValue()) WriteValue(writer, item);
                writer.WriteEndArray();
                break;
            case UntypedString node: writer.WriteStringValue(node.GetValue()); break;
            case UntypedBoolean node: writer.WriteBooleanValue(node.GetValue()); break;
            case UntypedInteger node: writer.WriteNumberValue(node.GetValue()); break;
            case UntypedLong node: writer.WriteNumberValue(node.GetValue()); break;
            case UntypedDouble node: writer.WriteNumberValue(node.GetValue()); break;
            case UntypedFloat node: writer.WriteNumberValue(node.GetValue()); break;
            case UntypedDecimal node: writer.WriteNumberValue(node.GetValue()); break;
            case string text: writer.WriteStringValue(text); break;
            case bool flag: writer.WriteBooleanValue(flag); break;
            case int number: writer.WriteNumberValue(number); break;
            case long number: writer.WriteNumberValue(number); break;
            case double number: writer.WriteNumberValue(number); break;
            case float number: writer.WriteNumberValue(number); break;
            case decimal number: writer.WriteNumberValue(number); break;
            case JsonElement element: element.WriteTo(writer); break;
            default: writer.WriteStringValue(Convert.ToString(value, CultureInfo.InvariantCulture)); break;
        }
    }

    private static UntypedNode Node(JsonElement element) => element.ValueKind switch
    {
        JsonValueKind.Object => new UntypedObject(element.EnumerateObject().ToDictionary(property => property.Name,
            property => Node(property.Value), StringComparer.Ordinal)),
        JsonValueKind.Array => new UntypedArray(element.EnumerateArray().Select(Node).ToList()),
        JsonValueKind.String => new UntypedString(element.GetString()),
        JsonValueKind.True => new UntypedBoolean(true),
        JsonValueKind.False => new UntypedBoolean(false),
        JsonValueKind.Number when element.TryGetInt64(out var number) => new UntypedLong(number),
        JsonValueKind.Number => new UntypedDouble(element.GetDouble()),
        _ => new UntypedNull(),
    };
}
