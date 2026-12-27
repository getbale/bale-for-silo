using System.Text.Json;
using Bale.Core.Settings;

namespace Bale.Core.Native;

/// <summary>
/// Slice 18 (docs/rust-port.md): <see cref="SubtitleAppearance"/>'s sanitizing and schema checks in
/// native/bale-core/src/subtitle_appearance.rs, and the record from what Rust decoded. The record and its enums stay here.
/// </summary>
internal static class BaleCoreSubtitleAppearance
{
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

    public static SubtitleAppearance FromAnswer(SubtitleAppearanceAnswer answer) => new(
        SubtitleAppearance.FontSizeFromWire(answer.FontSize) ?? throw Unexpected("font_size"),
        answer.FontFamily,
        answer.FontColor,
        answer.TextOpacity,
        answer.BackgroundColor,
        SubtitleAppearance.BackgroundStyleFromWire(answer.BackgroundStyle) ?? throw Unexpected("background_style"),
        answer.BackgroundOpacity,
        answer.TextOutline,
        answer.TextOutlineColor,
        SubtitleAppearance.PositionFromWire(answer.Position) ?? throw Unexpected("position"));

    /// <summary>The appearance for the call <c>settings.change</c>, which sanitizes it.</summary>
    public static void Write(Utf8JsonWriter json, SubtitleAppearance value)
    {
        json.WriteStartObject();
        json.WriteString("font_size", SubtitleAppearance.Wire(value.FontSize));
        json.WriteString("font_family", value.FontFamily);
        json.WriteString("font_color", value.FontColor);
        json.WriteNumber("text_opacity", value.TextOpacity);
        json.WriteString("background_color", value.BackgroundColor);
        json.WriteString("background_style", SubtitleAppearance.Wire(value.BackgroundStyle));
        json.WriteNumber("background_opacity", value.BackgroundOpacity);
        json.WriteBoolean("text_outline", value.TextOutline);
        json.WriteString("text_outline_color", value.TextOutlineColor);
        json.WriteString("position", SubtitleAppearance.Wire(value.Position));
        json.WriteEndObject();
    }

    private static string Required(JsonElement element, string name) =>
        element.GetProperty(name).GetString() ?? throw Unexpected(name);

    private static InvalidDataException Unexpected(string name) =>
        new($"subtitle_appearance: unexpected {name} from bale_core");
}
