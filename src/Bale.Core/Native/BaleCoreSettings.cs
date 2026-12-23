using System.Text.Json;

namespace Bale.Core.Native;

/// <summary>The writes of settings_calls.rs that both settings feeds use.</summary>
internal static class BaleCoreSettings
{
    /// <summary>Stores a value of the profile, or one that counts on this device only (<c>profile_device</c>).</summary>
    /// <param name="value">Writes the value.</param>
    public static Task WriteSettingAsync(this BaleCoreApi native, string key, string scope, Action<Utf8JsonWriter> value,
        CancellationToken cancellationToken) =>
        native.RunAsync("settings.write", cancellationToken, json =>
        {
            json.WriteString("key", key);
            json.WriteString("scope", scope);
            json.WritePropertyName("value");
            value(json);
        });

    /// <summary>Deletes the value of this scope: what the setting falls back to applies again.</summary>
    public static Task ClearSettingAsync(this BaleCoreApi native, string key, string scope, CancellationToken cancellationToken) =>
        native.RunAsync("settings.clear", cancellationToken, json =>
        {
            json.WriteString("key", key);
            json.WriteString("scope", scope);
        });
}

/// <summary>A setting as the server resolves it for the profile on this device.</summary>
/// <param name="DeviceOverride">This device has a value of its own.</param>
internal sealed record SettingAnswer<T>(T Value, bool DeviceOverride);

/// <summary>The call <c>settings.playback</c> (settings_calls/playback.rs).</summary>
/// <param name="BufferingQualityMode">Null on a server without the setting.</param>
internal sealed record PlaybackSettingsAnswer(SettingAnswer<bool> AutoPlayNext, SettingAnswer<int> NextUpPromptSeconds,
    SettingAnswer<string> IntroSkipMode, SettingAnswer<bool> AutoSkipCredits, SettingAnswer<string>? BufferingQualityMode);
