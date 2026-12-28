using System.Text.Json;
using Bale.Core.Settings;

namespace Bale.Core.Native;

/// <summary>What Settings gets from the app: what this Xbox keeps, and the answers to what only the app can do.</summary>
public sealed partial class AppPage
{
    /// <summary>A setting that this Xbox keeps was changed, or couldn't be.</summary>
    /// <param name="value">What this Xbox has now, kept or not.</param>
    public void TellSettingKept(string setting, bool isKept, string? value) =>
        Tell("setting_kept", json => WriteSettingKept(json, setting, isKept, value));

    internal static void WriteSettingKept(Utf8JsonWriter json, string setting, bool isKept, string? value)
    {
        json.WriteString("setting", setting);
        json.WriteBoolean("is_kept", isKept);
        json.WriteString("value", value);
    }

    /// <summary>The console's caption settings were read again.</summary>
    public void TellCaptionStyle(SystemCaptionStyle? style) => Tell("caption_style", json => WriteCaptionStyle(json, "style", style));

    private static void WriteOnThisXbox(Utf8JsonWriter json, OnThisXbox xbox)
    {
        json.WriteStartObject("on_this_xbox");
        json.WriteString("app_version", xbox.AppVersion);
        json.WriteBoolean("opens_last_profile", xbox.OpensLastProfile);
        json.WriteString("hardware_decoding", xbox.HardwareDecoding);
        json.WriteNumber("sdr_white_nits", xbox.SdrWhiteNits);
        json.WriteBoolean("uses_xbox_captions", xbox.UsesXboxCaptions);
        WriteCaptionStyle(json, "xbox_captions", xbox.XboxCaptions);
        json.WriteString("buffering_quality_mode", xbox.BufferingQuality is { } mode ? BufferingQualityModes.Wire(mode) : null);
        json.WriteString("accent", xbox.Accent);
        json.WriteString("server_accent", xbox.ServerAccent);
        json.WriteEndObject();
    }

    internal static void WriteCaptionStyle(Utf8JsonWriter json, string name, SystemCaptionStyle? style)
    {
        if (style is null)
        {
            json.WriteNull(name);
            return;
        }
        json.WriteStartObject(name);
        json.WriteString("font_color", style.FontColor);
        WritePercent(json, "font_opacity", style.FontOpacity);
        if (style.FontScale is { } scale) json.WriteNumber("font_scale", scale);
        else json.WriteNull("font_scale");
        json.WriteString("font", style.Font switch
        {
            SystemCaptionFont.MonospacedWithSerifs or SystemCaptionFont.MonospacedWithoutSerifs => "monospace",
            SystemCaptionFont.ProportionalWithSerifs => "serif",
            SystemCaptionFont.ProportionalWithoutSerifs => "sans_serif",
            _ => null,
        });
        json.WriteBoolean("has_outline", style.Edge == SystemCaptionEdge.Uniform);
        json.WriteString("background_color", style.BackgroundColor);
        WritePercent(json, "background_opacity", style.BackgroundOpacity);
        json.WriteEndObject();
    }

    private static void WritePercent(Utf8JsonWriter json, string name, int? percent)
    {
        if (percent is { } value) json.WriteNumber(name, value);
        else json.WriteNull(name);
    }
}
