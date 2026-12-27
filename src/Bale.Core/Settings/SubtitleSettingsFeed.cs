using Bale.Core.Detail;
using Bale.Core.Native;
using Bale.Core.Profiles;

namespace Bale.Core.Settings;

/// <summary>
/// The profile's subtitle preferences as the server resolves them for this device (ProfileSettingsController.kt
/// Snapshot): what Settings › Subtitles shows and what Detail's and Up Next's Auto subtitle start from.
/// </summary>
/// <param name="Language">A language tag; "" for no preference (the manifest's null).</param>
/// <param name="Mode">Behavior; auto when unset or unknown.</param>
/// <param name="ShowForced">Show Forced Subtitles; on by default.</param>
/// <param name="Known">False until a read succeeded.</param>
public sealed record SubtitlePreferences(string Language = "", SubtitleMode Mode = SubtitleModes.Default, bool ShowForced = true,
    bool Known = false)
{
    /// <summary>
    /// The Auto preview's inputs (TvItemDetailViewModel.kt loadSubtitlePreferences): no preference is null there, since
    /// the preview reads "" as "no subtitles".
    /// </summary>
    public SubtitleAutoContext AutoContext() => new(Language.Length == 0 ? null : Language, SubtitleModes.Wire(Mode), ShowForced);

    /// <summary>
    /// What Detail and Up Next start Auto from: the canonical values the Settings pane writes (TvItemDetailViewModel.kt
    /// resolves them through the same ProfileSettingsController the settings screen writes with), and the profile
    /// record's fields only when that read failed, as Android falls back for a server that cannot resolve canonically.
    /// The profile record is resolved without this device's value and, on a server from before the profile fields were
    /// served from the canonical store, still shows the value before the last canonical write. Null when neither is known.
    /// </summary>
    public static SubtitleAutoContext? AutoContextFor(SubtitlePreferences? resolved, Profile? profile) =>
        resolved is { Known: true } preferences ? preferences.AutoContext()
        : profile is null ? null : new(profile.SubtitleLanguage, profile.SubtitleMode, profile.ShowForcedSubtitles ?? true);
}

/// <summary><c>playback.subtitle_appearance</c> as the server resolves it for this profile and device.</summary>
/// <param name="Value">The stored appearance merged over the contract default; the default before a read.</param>
/// <param name="DeviceOverride">This device keeps its own (scope profile_device): Only on This Device is on.</param>
/// <param name="Known">False until a read succeeded.</param>
/// <param name="TextOpacitySupported">The server's contract knows textOpacity (revision 14), so the row shows.</param>
public sealed record SubtitleAppearanceSetting(SubtitleAppearance Value, bool DeviceOverride = false, bool Known = false,
    bool TextOpacitySupported = true);

/// <summary>
/// Settings › Subtitles' values: a view of what Rust remembers (viewer_settings.rs), which also reads and changes them.
/// Language, Behavior and Show Forced Subtitles are profile preferences: a change writes scope=profile and re-resolves,
/// keeping the optimistic value if only that read fails (ProfileSettingsController.kt). The appearance writes the
/// profile's value unless Only on This Device is on, which keeps this device's own (AndroidPlayerSettingsStore.kt
/// setSubtitleDeviceOverrideEnabled). Use Device Settings is a device-local switch per server and profile
/// (setSubtitleMatchesDevice, a local write).
/// </summary>
public sealed class SubtitleSettingsFeed
{
    public const string LanguageKey = SettingsLanguages.SubtitleLanguageKey;
    public const string ModeKey = SubtitleModes.Key;
    public const string ShowForcedKey = "playback.show_forced_subtitles";
    public const string AppearanceKey = SubtitleAppearance.Key;
    public const string DeviceScope = PlaybackSettingsFeed.DeviceScope;

    private readonly BaleCoreApi _native;
    private readonly Func<string?>? _scope;

    /// <param name="scope">The server and profile the values belong to (null while no profile is active).</param>
    internal SubtitleSettingsFeed(BaleCoreApi native, Func<string?>? scope = null)
    {
        _native = native;
        _scope = scope;
    }

    /// <summary>Device-local storage for Use Device Settings; the playback feed's memory unless set (tests use their own).</summary>
    public ISettingsMemory? Memory { get; set; } = PlaybackSettingsFeed.DefaultMemory;

    public SubtitlePreferences Preferences => _native.Settings.Subtitles.Preferences;

    /// <summary>The server's suggested_values for the Language picker (languages seen in the library).</summary>
    public IReadOnlyList<string> LanguageSuggestions => _native.Settings.Subtitles.LanguageSuggestions;

    public SubtitleAppearanceSetting Appearance => _native.Settings.Subtitles.Appearance;

    /// <summary>Use Device Settings for this server and profile: off unless this device turned it on.</summary>
    public bool MatchDevice
    {
        get
        {
            try { return MemoryKey() is { } key && Memory?.Read(key) == "1"; }
            catch (Exception) { return false; }
        }
    }

    /// <summary>Turns Use Device Settings on or off on this device; false when it could not be stored.</summary>
    public bool SetMatchDevice(bool on)
    {
        if (MemoryKey() is not { } key || Memory is not { } memory) return false;
        try
        {
            memory.Write(key, on ? "1" : "0");
            return true;
        }
        catch (Exception) { return false; }
    }

    /// <summary>
    /// What subtitles are drawn with: the console's caption settings over the stored appearance while Use Device Settings
    /// is on (AndroidPlayerSettingsStore.kt effectiveSubtitleAppearanceFlow), else the stored appearance.
    /// </summary>
    public SubtitleAppearance EffectiveAppearance(SystemCaptionStyle? system) =>
        MatchDevice && system is not null ? system.Apply(Appearance.Value) : Appearance.Value;

    /// <summary>Reads every value; a failed read throws and keeps the last known ones.</summary>
    public async Task<SubtitlePreferences> RefreshAsync(CancellationToken cancellationToken = default)
    {
        await _native.ReadSubtitleSettingsAsync(cancellationToken).ConfigureAwait(false);
        return Preferences;
    }

    /// <summary>Detail's and Up Next's read: the resolved preferences, or null when the read failed.</summary>
    public async Task<SubtitlePreferences?> ReadPreferencesAsync(CancellationToken cancellationToken = default)
    {
        try { return await RefreshAsync(cancellationToken).ConfigureAwait(false); }
        catch (Exception) when (!cancellationToken.IsCancellationRequested) { return null; }
    }

    /// <summary>
    /// Language: a tag writes the profile's value; "" (None) clears it, the contract's spelling of no preference
    /// (ProfileSettingsController.kt writeLanguage: the server's language_tag validator refuses "").
    /// </summary>
    public async Task<SubtitlePreferences> SetLanguageAsync(string tag, CancellationToken cancellationToken = default)
    {
        await _native.ChangeSettingAsync("subtitle_language", json => json.WriteStringValue(tag), cancellationToken).ConfigureAwait(false);
        return Preferences;
    }

    public async Task<SubtitlePreferences> SetModeAsync(SubtitleMode mode, CancellationToken cancellationToken = default)
    {
        await _native.ChangeSettingAsync("subtitle_mode", json => json.WriteStringValue(SubtitleModes.Wire(mode)), cancellationToken).ConfigureAwait(false);
        return Preferences;
    }

    public async Task<SubtitlePreferences> SetShowForcedAsync(bool on, CancellationToken cancellationToken = default)
    {
        await _native.ChangeSettingAsync("show_forced_subtitles", json => json.WriteBooleanValue(on), cancellationToken).ConfigureAwait(false);
        return Preferences;
    }

    /// <summary>
    /// An appearance edit (or Reset Appearance, with the contract default) saves the whole object to the profile, or to
    /// this device while Only on This Device is on (AndroidPlayerSettingsStore.kt updateSubtitleAppearance: "An edit no
    /// longer turns on the device override"). The resolution order (device, profile, default) makes it the effective value.
    /// </summary>
    public async Task<SubtitleAppearanceSetting> SetAppearanceAsync(SubtitleAppearance next, CancellationToken cancellationToken = default)
    {
        await _native.ChangeSettingAsync("subtitle_appearance", json => BaleCoreSubtitleAppearance.Write(json, next), cancellationToken).ConfigureAwait(false);
        return Appearance;
    }

    /// <summary>
    /// Only on This Device: on copies the appearance shown to this device's own value; off deletes it, so the profile's
    /// applies again, and rereads (setSubtitleDeviceOverrideEnabled).
    /// </summary>
    public async Task<SubtitleAppearanceSetting> SetAppearanceOnlyOnThisDeviceAsync(bool on, CancellationToken cancellationToken = default)
    {
        await _native.ChangeSettingAsync("appearance_of_this_device", json => json.WriteBooleanValue(on), cancellationToken).ConfigureAwait(false);
        return Appearance;
    }

    /// <summary>A local-settings key for this server and profile: a hash, so no address or id is stored in clear.</summary>
    private string? MemoryKey()
    {
        if (_scope?.Invoke() is not { Length: > 0 } scope) return null;
        var hash = System.Security.Cryptography.SHA256.HashData(System.Text.Encoding.UTF8.GetBytes(scope));
        return "subtitles_match_device." + Convert.ToHexString(hash, 0, 12).ToLowerInvariant();
    }
}
