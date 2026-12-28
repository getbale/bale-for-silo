using System.Text.Json;
using Bale.Core.Native;

namespace Bale.Core.Settings;

/// <summary>
/// The settings kept on this device that the player reads. Rust reads and writes them all (native/bale-core/src/app_storage): it
/// knows their stored names, their types and what a missing value means. A store that refuses throws <see cref="BaleCoreException"/>.
/// </summary>
public static class StoredSettings
{
    /// <summary>Settings › SDR Brightness (app_storage/device.rs's <c>SDR_WHITES</c>); the default when the stored value can't be read or isn't one.</summary>
    public static int SdrWhiteNits => Read(new("sdr_white_nits")).GetInt32();

    /// <summary><see cref="HardwareDecoding"/>; On when the stored value can't be read or isn't one.</summary>
    public static string HardwareDecodingMode => Text(new("hardware_decoding"))!;

    /// <summary>Which login the player's journal belongs to (repository/SequencedPlayback.kt); made when there is none.</summary>
    public static string PlaybackLogin(string accountScope) => Text(OfAccount(accountScope))!;

    /// <summary>For <see cref="ISettingsMemory"/>.</summary>
    public static string? Remembered(string what, string viewer) => Text(OfViewer(what, viewer));

    public static void Remember(string what, string viewer, string value) => BaleCoreNative.Call("storage.write_setting", json =>
    {
        Write(json, OfViewer(what, viewer));
        json.WriteString("value", value);
    }, BaleCoreJson.Default.JsonElement);

    /// <summary>A setting's name in calls.rs, and what says whose it is.</summary>
    private readonly record struct Setting(string Name, Action<Utf8JsonWriter>? Whose = null);

    private static Setting OfAccount(string scope) => new("playback_login", json => json.WriteString("account_scope", scope));

    private static Setting OfViewer(string what, string viewer) => new("remembered", json =>
    {
        json.WriteString("what", what);
        json.WriteString("viewer", viewer);
    });

    private static string? Text(Setting setting) => Read(setting).GetString();

    private static JsonElement Read(Setting setting) =>
        BaleCoreNative.Call("storage.read_setting", json => Write(json, setting), BaleCoreJson.Default.JsonElement);

    private static void Write(Utf8JsonWriter json, Setting setting)
    {
        json.WriteString("setting", setting.Name);
        setting.Whose?.Invoke(json);
    }
}
