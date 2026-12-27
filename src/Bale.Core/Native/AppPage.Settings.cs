using System.Text.Json;
using Bale.Core.Settings;

namespace Bale.Core.Native;

/// <summary>What Settings gets from the app: what this Xbox keeps, and the answers to what only the app can do.</summary>
public sealed partial class AppPage
{
    internal static byte[] SettingsStart() => Json(json => json.WriteString("page", "settings"));

    /// <summary>What Customize Home starts with.</summary>
    internal static byte[] HomeSectionsStart() => Json(json => json.WriteString("page", "home_sections"));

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

    /// <summary>The account was read.</summary>
    public void TellAccount(string? username) => Tell("account", json => json.WriteString("username", username));

    /// <summary>The connection was read, or something is new about it.</summary>
    public void TellConnection(ServerConnection connection) => Tell("connection", json => WriteConnection(json, connection, TimeZoneInfo.Local));

    /// <summary>The speed test is over.</summary>
    /// <param name="notice">Why it has no result to show.</param>
    public void TellSpeedTested(ConnectionSpeedNotice? notice) =>
        Tell("speed_tested", json => WriteSpeedTested(json, notice, DateTimeOffset.UtcNow));

    /// <summary>The page counts a server's wait down from now.</summary>
    internal static void WriteSpeedTested(Utf8JsonWriter json, ConnectionSpeedNotice? notice, DateTimeOffset now)
    {
        if (notice is null)
        {
            json.WriteNull("notice");
            return;
        }
        json.WriteStartObject("notice");
        json.WriteString("kind", BaleCoreConnection.NoticeKindWire(notice.Kind));
        if (notice.RetryUntil is { } until) json.WriteNumber("retry_after_ms", (long)(until - now).TotalMilliseconds);
        else json.WriteNull("retry_after_ms");
        json.WriteEndObject();
    }

    /// <summary>The server was asked to forget the speed it learned.</summary>
    public void TellLearnedLimitReset(bool isDone) => Tell("learned_limit_reset", json => json.WriteBoolean("is_done", isDone));

    private static void WriteOnThisXbox(Utf8JsonWriter json, OnThisXbox xbox, TimeZoneInfo zone)
    {
        json.WriteStartObject("on_this_xbox");
        json.WriteString("server_name", xbox.ServerName);
        json.WriteString("server_address", xbox.ServerAddress);
        json.WriteString("app_version", xbox.AppVersion);
        json.WriteString("profile_name", xbox.ProfileName);
        json.WriteString("username", xbox.Username);
        json.WriteString("saved_username", xbox.SavedUsername);
        json.WriteBoolean("opens_last_profile", xbox.OpensLastProfile);
        json.WriteString("hardware_decoding", xbox.HardwareDecoding);
        json.WriteNumber("sdr_white_nits", xbox.SdrWhiteNits);
        json.WriteBoolean("uses_xbox_captions", xbox.UsesXboxCaptions);
        WriteCaptionStyle(json, "xbox_captions", xbox.XboxCaptions);
        json.WriteString("buffering_quality_mode", xbox.BufferingQuality is { } mode ? BufferingQualityModes.Wire(mode) : null);
        json.WriteString("accent", xbox.Accent);
        json.WriteString("server_accent", xbox.ServerAccent);
        json.WriteStartObject("connection");
        WriteConnection(json, xbox.Connection, zone);
        json.WriteEndObject();
        json.WriteEndObject();
    }

    /// <param name="zone">The viewer's: the learned limit says on which day it was learned.</param>
    internal static void WriteConnection(Utf8JsonWriter json, ServerConnection connection, TimeZoneInfo zone)
    {
        json.WritePropertyName("state");
        if (connection.State is { } state) BaleCoreConnection.WriteConnectionState(json, state, zone);
        else json.WriteNullValue();
        json.WriteBoolean("offered", connection.Offered);
        json.WriteBoolean("metered", connection.Metered);
        json.WriteBoolean("is_testing", connection.IsTesting);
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
