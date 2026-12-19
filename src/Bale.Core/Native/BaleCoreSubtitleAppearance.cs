using System.Text.Json;
using Bale.Core.Settings;
using Microsoft.Kiota.Abstractions.Serialization;

namespace Bale.Core.Native;

/// <summary>
/// Slice 18 (docs/rust-port.md): <see cref="SubtitleAppearance"/>'s decoding, sanitizing and schema checks in
/// native/bale-core/src/subtitle_appearance.rs. The record, its enums and the Kiota nodes stay here.
/// </summary>
internal static class BaleCoreSubtitleAppearance
{
    public static bool SupportsTextOpacity(long? contractRevision) =>
        BaleCoreNative.Call("subtitle_appearance.supports_text_opacity", writer =>
        {
            if (contractRevision is { } revision) writer.WriteNumber("revision", revision);
            else writer.WriteNull("revision");
        }, BaleCoreJson.Default.Boolean);

    public static string? Hex(string? value) =>
        BaleCoreNative.Call("subtitle_appearance.hex", writer => writer.Text("input", value), BaleCoreJson.Default.String);

    public static bool ValidFamily(string? value) =>
        BaleCoreNative.Call("subtitle_appearance.valid_family", writer => writer.Text("input", value), BaleCoreJson.Default.Boolean);

    public static (byte Red, byte Green, byte Blue) Rgb(string hex)
    {
        var channels = BaleCoreNative.Call("subtitle_appearance.rgb", writer => writer.WriteString("input", hex),
            BaleCoreJson.Default.JsonElement);
        return ((byte)channels[0].GetInt32(), (byte)channels[1].GetInt32(), (byte)channels[2].GetInt32());
    }

    public static SubtitleAppearance Sanitized(SubtitleAppearance value)
    {
        var safe = BaleCoreNative.Call("subtitle_appearance.sanitized", writer =>
        {
            writer.WriteString("font_family", value.FontFamily);
            writer.WriteString("font_color", value.FontColor);
            writer.WriteString("background_color", value.BackgroundColor);
            writer.WriteString("text_outline_color", value.TextOutlineColor);
            writer.WriteNumber("background_opacity", value.BackgroundOpacity);
            writer.WriteNumber("text_opacity", value.TextOpacity);
        }, BaleCoreJson.Default.JsonElement);
        return value with
        {
            FontFamily = Required(safe, "font_family"),
            FontColor = Required(safe, "font_color"),
            BackgroundColor = Required(safe, "background_color"),
            TextOutlineColor = Required(safe, "text_outline_color"),
            BackgroundOpacity = safe.GetProperty("background_opacity").GetInt32(),
            TextOpacity = safe.GetProperty("text_opacity").GetInt32(),
        };
    }

    public static SubtitleAppearance FromWire(UntypedNode? node)
    {
        var result = BaleCoreNative.Call("subtitle_appearance.from_wire", writer =>
        {
            if (node is not UntypedObject value)
            {
                writer.WriteNull("fields");
                return;
            }
            writer.WriteStartObject("fields");
            foreach (var (name, field) in value.GetValue())
            {
                writer.WriteStartObject(name);
                WriteNode(writer, field);
                writer.WriteEndObject();
            }
            writer.WriteEndObject();
        }, BaleCoreJson.Default.JsonElement);
        return new SubtitleAppearance(
            SubtitleAppearance.FontSizeFromWire(Required(result, "font_size")) ?? throw Unexpected("font_size"),
            Required(result, "font_family"),
            Required(result, "font_color"),
            result.GetProperty("text_opacity").GetInt32(),
            Required(result, "background_color"),
            SubtitleAppearance.BackgroundStyleFromWire(Required(result, "background_style")) ?? throw Unexpected("background_style"),
            result.GetProperty("background_opacity").GetInt32(),
            result.GetProperty("text_outline").GetBoolean(),
            Required(result, "text_outline_color"),
            SubtitleAppearance.PositionFromWire(Required(result, "position")) ?? throw Unexpected("position"));
    }

    /// <summary>
    /// One property as a tagged value. Kiota's node types decide the tag; a decimal is reduced here to its whole
    /// value (clamped to a long) or null, as <c>PlaybackSettingsFeed.Integer</c> reads it.
    /// </summary>
    private static void WriteNode(Utf8JsonWriter writer, UntypedNode? node)
    {
        switch (node)
        {
            case UntypedString text when text.GetValue() is { } content:
                writer.WriteString("t", "string");
                writer.WriteString("v", content);
                break;
            case UntypedBoolean flag:
                writer.WriteString("t", "bool");
                writer.WriteBoolean("v", flag.GetValue());
                break;
            case UntypedInteger number:
                writer.WriteString("t", "integer");
                writer.WriteNumber("v", number.GetValue());
                break;
            case UntypedLong number:
                writer.WriteString("t", "integer");
                writer.WriteNumber("v", number.GetValue());
                break;
            case UntypedDecimal number:
                writer.WriteString("t", "whole");
                var value = number.GetValue();
                if (decimal.Truncate(value) == value) writer.WriteNumber("v", (long)Math.Clamp(value, long.MinValue, long.MaxValue));
                else writer.WriteNull("v");
                break;
            default:
                writer.WriteString("t", "other");
                break;
        }
    }

    private static string Required(JsonElement element, string name) =>
        element.GetProperty(name).GetString() ?? throw Unexpected(name);

    private static InvalidDataException Unexpected(string name) =>
        new($"subtitle_appearance: unexpected {name} from bale_core");
}
