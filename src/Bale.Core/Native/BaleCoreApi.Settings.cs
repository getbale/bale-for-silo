using System.Runtime.InteropServices;
using System.Text.Json;

namespace Bale.Core.Native;

/// <summary>
/// The settings Rust remembers for the profile that watches (native/bale-core/src/viewer_settings.rs), asked without a
/// call. Rust has the one copy; <see cref="Settings"/> only keeps how its latest version reads in C#.
/// </summary>
internal sealed partial class BaleCoreApi
{
    private readonly object _settingsGate = new();
    private ulong _settingsVersion;
    private KnownSettings? _settings;

    /// <summary>The settings as they are known now. The same object while nothing changed: the player asks on every tick.</summary>
    public unsafe KnownSettings Settings
    {
        get
        {
            lock (_settingsGate)
            {
                byte* json;
                nuint length;
                int status;
                try
                {
                    status = bale_core_settings_known(_session, ref _settingsVersion, out json, out length);
                }
                catch (ObjectDisposedException) when (_settings is not null)
                {
                    // Closed with its client: the player still asks while it ends, and nothing changes any more.
                    return _settings;
                }
                if (status < 0) throw new BaleCoreException("The known settings can't be read.");
                if (status == 0) return _settings!;
                try
                {
                    var answer = JsonSerializer.Deserialize(new ReadOnlySpan<byte>(json, checked((int)length)), BaleCoreApiJson.Default.KnownSettingsAnswer)!;
                    return _settings = KnownSettings.From(answer);
                }
                finally
                {
                    BaleCoreNative.Free(json, length);
                }
            }
        }
    }

    /// <summary>Another account or profile comes: its settings aren't known yet, and what is under way for the last one doesn't count.</summary>
    public void ForgetSettings()
    {
        if (!_session.IsClosed) bale_core_settings_forget(_session);
    }

    /// <summary>Reads the playback settings into Rust's memory.</summary>
    public Task ReadPlaybackSettingsAsync(CancellationToken cancellationToken) => ReadSettingsAsync("settings.playback", cancellationToken);

    /// <summary>Reads the subtitle settings into Rust's memory.</summary>
    public Task ReadSubtitleSettingsAsync(CancellationToken cancellationToken) => ReadSettingsAsync("settings.subtitles", cancellationToken);

    private Task ReadSettingsAsync(string call, CancellationToken cancellationToken)
    {
        var viewer = Settings.Viewer;
        return RunAsync(call, cancellationToken, json => json.WriteNumber("viewer", viewer));
    }

    /// <summary>Stores a changed setting on the server and in Rust's memory.</summary>
    /// <param name="change">The name in viewer_settings/changes.rs.</param>
    /// <param name="value">Writes the new value; null: the profile's setting counts again.</param>
    public Task ChangeSettingAsync(string change, Action<Utf8JsonWriter>? value, CancellationToken cancellationToken)
    {
        var viewer = Settings.Viewer;
        return RunAsync("settings.change", cancellationToken, json =>
        {
            json.WriteNumber("viewer", viewer);
            json.WriteStartObject("change");
            json.WritePropertyName(change);
            if (value is null) json.WriteNullValue();
            else value(json);
            json.WriteEndObject();
        });
    }

    [DllImport(Library, ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    private static extern unsafe int bale_core_settings_known(SessionHandle session, ref ulong version, out byte* json, out nuint length);

    [DllImport(Library, ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    private static extern void bale_core_settings_forget(SessionHandle session);
}
