using System.Text.Json;
using Bale.Core.Native;
using Bale.Core.Playback;

namespace Bale.Core.Settings;

/// <summary>A boolean setting as the server resolves it for this profile and device.</summary>
/// <param name="Value">The effective value.</param>
/// <param name="DeviceOverride">True when this device stores its own value (scope profile_device).</param>
/// <param name="Known">False until a read succeeded; <paramref name="Value"/> is then the default.</param>
public sealed record BooleanSetting(bool Value, bool DeviceOverride = false, bool Known = false);

/// <summary>An integer setting as the server resolves it for this profile and device.</summary>
/// <param name="Value">The effective value.</param>
/// <param name="DeviceOverride">True when this device stores its own value (scope profile_device).</param>
/// <param name="Known">False until a read succeeded; <paramref name="Value"/> is then the default.</param>
public sealed record IntegerSetting(int Value, bool DeviceOverride = false, bool Known = false);

/// <summary><c>playback.buffering_quality_mode</c> as the server resolves it for this profile and device.</summary>
/// <param name="Value">The effective mode; the default (<c>always</c>) before a read or on a server without the setting.</param>
/// <param name="DeviceOverride">True when this device stores its own value (scope profile_device).</param>
/// <param name="Supported">
/// The server defines the key. Settings shows the row only then; a server without it plays <c>always</c>
/// and nothing on this device stands in for it (buffering-quality design, "The setting").
/// </param>
public sealed record BufferingQualitySetting(BufferingQualityMode Value = BufferingQualityModes.Default,
    bool DeviceOverride = false, bool Supported = false);

/// <summary><c>playback.intro_skip_mode</c> as the server resolves it for this profile and device.</summary>
/// <param name="Value">The effective mode; the contract default (<c>ask</c>) before a read or for a value Bale does not know.</param>
/// <param name="DeviceOverride">True when this device stores its own value (scope profile_device).</param>
/// <param name="Known">False until a read succeeded.</param>
public sealed record IntroSkipSetting(IntroSkipMode Value = IntroSkipModes.Default, bool DeviceOverride = false, bool Known = false);

/// <summary>
/// What happens when an episode ends: one choice for <c>playback.next_up_enabled</c> and <c>playback.auto_play_next</c>, as in
/// both TV apps (Android SettingsModes.kt, tvOS PlayerSettings.swift).
/// </summary>
public enum NextEpisodeMode
{
    /// <summary>The next episode starts after a countdown.</summary>
    AutoPlay,
    /// <summary>The Up Next card waits for the viewer.</summary>
    Ask,
    /// <summary>No card: the player closes at the end.</summary>
    Off,
}

/// <summary>Next episode as the server resolves it for this profile and device.</summary>
/// <param name="Mode">The effective mode; the default (auto-play) before a read.</param>
/// <param name="DeviceOverride">True when this device stores its own value for either key (scope profile_device).</param>
/// <param name="OffersOff">The server defines <c>playback.next_up_enabled</c>; without it there is no Off.</param>
public sealed record NextEpisodeSetting(NextEpisodeMode Mode = NextEpisodeMode.AutoPlay, bool DeviceOverride = false, bool OffersOff = false);

/// <summary><c>playback.audio_language</c>: the server picks each file's audio track by it, as it stands in the title's answer.</summary>
/// <param name="Language">
/// A language tag; "" for none: the title's original language, or the file's own default on a server from before that.
/// </param>
/// <param name="DeviceOverride">True when this device stores its own value (scope profile_device).</param>
/// <param name="OffersOriginal">The server knows the original language as a choice of its own.</param>
/// <param name="Known">False until a read succeeded.</param>
public sealed record AudioLanguageSetting(string Language = "", bool DeviceOverride = false, bool OffersOriginal = false, bool Known = false);

/// <summary>Small device-local key/value storage for settings memory (local settings on the console).</summary>
public interface ISettingsMemory
{
    string? Read(string key);
    void Write(string key, string value);
}

/// <summary>
/// The playback settings the player uses, read and changed by Rust (settings_calls.rs); the last known values stay here.
/// Writes follow the Android TV app (PlayerSettingsStore.kt): a change on the TV stores a
/// profile_device override, and "Use profile setting" deletes that override.
/// </summary>
public sealed partial class PlaybackSettingsFeed
{
    public const string AutoPlayNextKey = "playback.auto_play_next";
    public const string NextUpEnabledKey = "playback.next_up_enabled";
    public const string NextUpPromptSecondsKey = "playback.next_up_prompt_seconds";
    public const string IntroSkipModeKey = IntroSkipModes.Key;
    public const string AutoSkipCreditsKey = "playback.auto_skip_credits";
    public const string AudioLanguageKey = "playback.audio_language";
    public const string BufferingQualityModeKey = BufferingQualityModes.Key;
    public const string DeviceScope = "profile_device";

    private readonly object _sync = new();
    private readonly Func<string?>? _scope;
    private BooleanSetting _autoPlayNext = new(true);
    /// <summary><c>playback.next_up_enabled</c>; Known only on a server that defines it.</summary>
    private BooleanSetting _nextUpEnabled = new(true);
    private IntegerSetting _nextUpPromptSeconds = new(NextUpPrompt.DefaultSeconds);
    private IntroSkipSetting _introSkip = new();
    private BooleanSetting _autoSkipCredits = new(false);
    private AudioLanguageSetting _audioLanguage = new();
    private IReadOnlyList<string> _audioLanguageSuggestions = [];
    private BufferingQualitySetting _bufferingQuality = new();
    private bool _bufferingRead;
    private int _generation;

    /// <summary>Last known auto-play value; defaults to on (the server's default) before a read.</summary>
    public BooleanSetting AutoPlayNext { get { lock (_sync) return _autoPlayNext; } }

    /// <summary>Last known <c>playback.auto_play_next</c> and <c>playback.next_up_enabled</c> together.</summary>
    public NextEpisodeSetting NextEpisode
    {
        get
        {
            lock (_sync)
            {
                return new(!_nextUpEnabled.Value ? NextEpisodeMode.Off : _autoPlayNext.Value ? NextEpisodeMode.AutoPlay : NextEpisodeMode.Ask,
                    _autoPlayNext.DeviceOverride || _nextUpEnabled.DeviceOverride, _nextUpEnabled.Known);
            }
        }
    }

    /// <summary>
    /// Last known Skip Intros mode (TvSettingsScreen.kt's picker); <c>ask</c>, the contract default, before a read, as
    /// AndroidPlayerSettingsStore.kt's introSkipModeFlow starts. The player reads it on every tick, so a change made in
    /// Settings or a read that lands mid-intro re-evaluates the intro at once (IntroAutoSkipController.kt).
    /// </summary>
    public IntroSkipSetting IntroSkip { get { lock (_sync) return _introSkip; } }

    /// <summary>
    /// Last known Skip Credits switch (<c>playback.auto_skip_credits</c>, default off): on, the player skips each
    /// credits occurrence by itself once (silo-apple PlayerViewModel.swift CreditsAutoSkipPolicy).
    /// </summary>
    public BooleanSetting AutoSkipCredits { get { lock (_sync) return _autoSkipCredits; } }

    /// <summary>Last known audio language.</summary>
    public AudioLanguageSetting AudioLanguage { get { lock (_sync) return _audioLanguage; } }

    /// <summary>The spoken languages seen in the library.</summary>
    public IReadOnlyList<string> AudioLanguageSuggestions { get { lock (_sync) return _audioLanguageSuggestions; } }

    /// <summary>
    /// Last known Show Next Up lead: seconds before the end of the file the Up Next card opens (0 = only at the end).
    /// Defaults to 30 before a read, as the TV apps' settings stores do (TvPlayerViewModel.kt nextUpPromptSeconds,
    /// PlayerSettings.swift). Read with auto-play: both keys came with the first settings manifest.
    /// </summary>
    public IntegerSetting NextUpPromptSeconds { get { lock (_sync) return _nextUpPromptSeconds; } }

    /// <summary>
    /// Device-local memory of the last buffering-quality mode seen per server and profile, so a start before the
    /// first read uses it instead of the default (the official apps keep the last mode on the device). The app sets it
    /// once at launch, before any client exists; null keeps the session-only behaviour.
    /// </summary>
    public static ISettingsMemory? DefaultMemory { get; set; }

    /// <summary>This feed's memory; <see cref="DefaultMemory"/> unless set (tests use their own).</summary>
    public ISettingsMemory? Memory { get; set; } = DefaultMemory;

    /// <param name="scope">The server and profile the values belong to (null while no profile is active).</param>
    internal PlaybackSettingsFeed(BaleCoreApi native, Func<string?>? scope = null)
    {
        Native = native;
        _scope = scope;
    }

    internal BaleCoreApi Native { get; }

    /// <summary>
    /// Last known buffering-quality mode. A start never waits for a read: until one lands it plays the last mode seen
    /// for this profile (this session, else on this device), and the default before that.
    /// </summary>
    public BufferingQualitySetting BufferingQuality
    {
        get
        {
            lock (_sync)
            {
                if (_bufferingRead || MemoryKey() is not { } key
                    || BufferingQualityModes.FromWire(Memory?.Read(key)) is not { } remembered) return _bufferingQuality;
                return _bufferingQuality with { Value = remembered, Supported = true };
            }
        }
    }

    /// <summary>A local-settings key for this server and profile: a hash, so no address or id is stored in clear.</summary>
    private string? MemoryKey(string setting = "buffering_mode")
    {
        if (_scope?.Invoke() is not { Length: > 0 } scope) return null;
        var hash = System.Security.Cryptography.SHA256.HashData(System.Text.Encoding.UTF8.GetBytes(scope));
        return setting + "." + Convert.ToHexString(hash, 0, 12).ToLowerInvariant();
    }

    private void Remember(BufferingQualitySetting setting)
    {
        // Only a mode the server defines is remembered: a server without the key plays the default.
        if (!setting.Supported || MemoryKey() is not { } key) return;
        try { Memory?.Write(key, BufferingQualityModes.Wire(setting.Value)); }
        catch (Exception) { /* Memory is a convenience; a failed write keeps the session value. */ }
    }

    public void Reset()
    {
        lock (_sync)
        {
            _generation++;
            _autoPlayNext = new(true);
            _nextUpEnabled = new(true);
            _nextUpPromptSeconds = new(NextUpPrompt.DefaultSeconds);
            _introSkip = new();
            _autoSkipCredits = new(false);
            _audioLanguage = new();
            _audioLanguageSuggestions = [];
            _bufferingQuality = new();
            _bufferingRead = false;
            _episodeImages = EpisodeImagePreference.Unknown;
            _titleArt = null;
            _artworkRead = null;
        }
    }

    /// <summary>
    /// Reads the effective values of Next episode, the Show Next Up lead, Skip Intros, Skip Credits, the audio language and
    /// the buffering-quality mode; a failed read keeps the last known values.
    /// </summary>
    public async Task<BooleanSetting> RefreshAsync(CancellationToken cancellationToken = default)
    {
        var generation = Generation();
        var read = await Native.CallAsync("settings.playback", BaleCoreApiJson.Default.PlaybackSettingsAnswer, cancellationToken)
            .ConfigureAwait(false);
        var (prompt, intro, credits) = (read.NextUpPromptSeconds, read.IntroSkipMode, read.AutoSkipCredits);
        var mode = read.BufferingQualityMode is { } buffering
            ? new BufferingQualitySetting(BufferingQualityModes.FromWire(buffering.Value) ?? BufferingQualityModes.Default,
                buffering.DeviceOverride, true)
            : new BufferingQualitySetting();
        var nextUp = read.NextUpEnabled is { } enabled ? new BooleanSetting(enabled.Value, enabled.DeviceOverride, true) : new BooleanSetting(true);
        lock (_sync)
        {
            if (generation == _generation)
            {
                _nextUpEnabled = nextUp;
                _nextUpPromptSeconds = new(prompt.Value, prompt.DeviceOverride, true);
                _introSkip = new(IntroSkipModes.FromWire(intro.Value) ?? IntroSkipModes.Default, intro.DeviceOverride, true);
                _autoSkipCredits = new(credits.Value, credits.DeviceOverride, true);
                _audioLanguage = new(read.AudioLanguage.Value, read.AudioLanguage.DeviceOverride, read.OffersOriginalLanguage, true);
                _audioLanguageSuggestions = read.AudioLanguageSuggestions;
                _bufferingQuality = mode;
                _bufferingRead = true;
                Remember(mode);
            }
        }
        return Store(generation, new BooleanSetting(read.AutoPlayNext.Value, read.AutoPlayNext.DeviceOverride, true));
    }

    /// <summary>Stores a device override (what toggling the switch on the TV does).</summary>
    public async Task<BooleanSetting> SetAutoPlayNextAsync(bool value, CancellationToken cancellationToken = default)
    {
        var generation = Generation();
        await PutDeviceValueAsync(AutoPlayNextKey, json => json.WriteBooleanValue(value), cancellationToken).ConfigureAwait(false);
        return Store(generation, new BooleanSetting(value, true, true));
    }

    /// <summary>Drops the device override so the profile's value applies again, then rereads it.</summary>
    public async Task<BooleanSetting> UseProfileSettingAsync(CancellationToken cancellationToken = default)
    {
        await DeleteDeviceValueAsync(AutoPlayNextKey, cancellationToken).ConfigureAwait(false);
        return await RefreshAsync(cancellationToken).ConfigureAwait(false);
    }

    /// <summary>
    /// Stores a mode for this device: Off also turns auto-play off, and the others turn Next Up back on (setNextEpisodeMode in
    /// both TV apps). The key that decides goes last, or first for Off, so that a failure in between leaves the old mode or
    /// the new one.
    /// </summary>
    public async Task<NextEpisodeSetting> SetNextEpisodeAsync(NextEpisodeMode mode, CancellationToken cancellationToken = default)
    {
        var (generation, offers) = (Generation(), NextEpisode.OffersOff);
        if (mode == NextEpisodeMode.Off)
        {
            if (!offers) return NextEpisode;
            await SetNextUpEnabledAsync(false, generation, cancellationToken).ConfigureAwait(false);
        }
        await SetAutoPlayNextAsync(mode == NextEpisodeMode.AutoPlay, cancellationToken).ConfigureAwait(false);
        if (mode != NextEpisodeMode.Off && offers) await SetNextUpEnabledAsync(true, generation, cancellationToken).ConfigureAwait(false);
        return NextEpisode;
    }

    private async Task SetNextUpEnabledAsync(bool value, int generation, CancellationToken cancellationToken)
    {
        await PutDeviceValueAsync(NextUpEnabledKey, json => json.WriteBooleanValue(value), cancellationToken).ConfigureAwait(false);
        lock (_sync)
        {
            if (generation == _generation) _nextUpEnabled = new(value, true, true);
        }
    }

    /// <summary>"Use profile setting" for Next episode: drop this device's values, then reread.</summary>
    public async Task<NextEpisodeSetting> UseProfileNextEpisodeAsync(CancellationToken cancellationToken = default)
    {
        if (NextEpisode.OffersOff) await DeleteDeviceValueAsync(NextUpEnabledKey, cancellationToken).ConfigureAwait(false);
        await DeleteDeviceValueAsync(AutoPlayNextKey, cancellationToken).ConfigureAwait(false);
        await RefreshAsync(cancellationToken).ConfigureAwait(false);
        return NextEpisode;
    }

    /// <summary>Picking a mode on the TV stores a device override (TvSettingsScreen.kt PlaybackPicker.IntroSkipMode).</summary>
    public async Task<IntroSkipSetting> SetIntroSkipModeAsync(IntroSkipMode mode, CancellationToken cancellationToken = default)
    {
        var generation = Generation();
        await PutDeviceValueAsync(IntroSkipModeKey, json => json.WriteStringValue(IntroSkipModes.Wire(mode)), cancellationToken).ConfigureAwait(false);
        var setting = new IntroSkipSetting(mode, true, true);
        lock (_sync)
        {
            if (generation == _generation) _introSkip = setting;
        }
        return setting;
    }

    /// <summary>"Use profile setting" in the Skip Intros picker: drop this device's value, then reread.</summary>
    public async Task<IntroSkipSetting> UseProfileIntroSkipModeAsync(CancellationToken cancellationToken = default)
    {
        await DeleteDeviceValueAsync(IntroSkipModeKey, cancellationToken).ConfigureAwait(false);
        await RefreshAsync(cancellationToken).ConfigureAwait(false);
        return IntroSkip;
    }

    /// <summary>The Skip Credits switch stores a device override (TvSettingsScreen.kt SettingsToggleRow).</summary>
    public async Task<BooleanSetting> SetAutoSkipCreditsAsync(bool value, CancellationToken cancellationToken = default)
    {
        var generation = Generation();
        await PutDeviceValueAsync(AutoSkipCreditsKey, json => json.WriteBooleanValue(value), cancellationToken).ConfigureAwait(false);
        var setting = new BooleanSetting(value, true, true);
        lock (_sync)
        {
            if (generation == _generation) _autoSkipCredits = setting;
        }
        return setting;
    }

    /// <summary>Skip Credits' "Use Profile Setting" row: drop this device's value, then reread.</summary>
    public async Task<BooleanSetting> UseProfileAutoSkipCreditsAsync(CancellationToken cancellationToken = default)
    {
        await DeleteDeviceValueAsync(AutoSkipCreditsKey, cancellationToken).ConfigureAwait(false);
        await RefreshAsync(cancellationToken).ConfigureAwait(false);
        return AutoSkipCredits;
    }

    /// <summary>Picking a language stores a device override (TVPlaybackSettingsView.swift, SettingsPlayback.kt).</summary>
    /// <param name="language">A language tag.</param>
    public async Task<AudioLanguageSetting> SetAudioLanguageAsync(string language, CancellationToken cancellationToken = default)
    {
        var generation = Generation();
        await PutDeviceValueAsync(AudioLanguageKey, json => json.WriteStringValue(language), cancellationToken).ConfigureAwait(false);
        lock (_sync)
        {
            var setting = _audioLanguage with { Language = language, DeviceOverride = true, Known = true };
            if (generation == _generation) _audioLanguage = setting;
            return setting;
        }
    }

    /// <summary>"Use profile setting" for the audio language: drop this device's value, then reread.</summary>
    public async Task<AudioLanguageSetting> UseProfileAudioLanguageAsync(CancellationToken cancellationToken = default)
    {
        await DeleteDeviceValueAsync(AudioLanguageKey, cancellationToken).ConfigureAwait(false);
        await RefreshAsync(cancellationToken).ConfigureAwait(false);
        return AudioLanguage;
    }

    /// <summary>
    /// Picking a lead in Show Next Up stores a device override (TvSettingsScreen.kt PlaybackPicker.NextUpPrompt,
    /// onNextUpPromptSecondsChanged); the player reads it on its next tick.
    /// </summary>
    public async Task<IntegerSetting> SetNextUpPromptSecondsAsync(int seconds, CancellationToken cancellationToken = default)
    {
        var value = NextUpPrompt.Clamp(seconds);
        var generation = Generation();
        await PutDeviceValueAsync(NextUpPromptSecondsKey, json => json.WriteNumberValue(value), cancellationToken).ConfigureAwait(false);
        var setting = new IntegerSetting(value, true, true);
        lock (_sync)
        {
            if (generation == _generation) _nextUpPromptSeconds = setting;
        }
        return setting;
    }

    /// <summary>"Use profile setting" in the Show Next Up picker: drop this device's value, then reread.</summary>
    public async Task<IntegerSetting> UseProfileNextUpPromptSecondsAsync(CancellationToken cancellationToken = default)
    {
        await DeleteDeviceValueAsync(NextUpPromptSecondsKey, cancellationToken).ConfigureAwait(false);
        await RefreshAsync(cancellationToken).ConfigureAwait(false);
        return NextUpPromptSeconds;
    }

    private Task PutDeviceValueAsync(string key, Action<Utf8JsonWriter> value, CancellationToken cancellationToken) =>
        Native.WriteSettingAsync(key, DeviceScope, value, cancellationToken);

    private Task DeleteDeviceValueAsync(string key, CancellationToken cancellationToken) =>
        Native.ClearSettingAsync(key, DeviceScope, cancellationToken);

    /// <summary>Picking a mode on the TV stores a device override (TvSettingsScreen.kt's picker sheet).</summary>
    public async Task<BufferingQualitySetting> SetBufferingQualityModeAsync(BufferingQualityMode mode,
        CancellationToken cancellationToken = default)
    {
        var generation = Generation();
        await PutDeviceValueAsync(BufferingQualityModeKey, json => json.WriteStringValue(BufferingQualityModes.Wire(mode)), cancellationToken).ConfigureAwait(false);
        var setting = new BufferingQualitySetting(mode, true, true);
        lock (_sync)
        {
            if (generation == _generation)
            {
                _bufferingQuality = setting;
                _bufferingRead = true;
                Remember(setting);
            }
        }
        return setting;
    }

    /// <summary>"Use profile setting" in the mode picker: drop this device's value, then reread.</summary>
    public async Task<BufferingQualitySetting> UseProfileBufferingQualityModeAsync(CancellationToken cancellationToken = default)
    {
        await DeleteDeviceValueAsync(BufferingQualityModeKey, cancellationToken).ConfigureAwait(false);
        await RefreshAsync(cancellationToken).ConfigureAwait(false);
        return BufferingQuality;
    }

    /// <summary>Tests: adopt a mode without a read.</summary>
    internal void StoreBufferingQuality(BufferingQualitySetting setting)
    {
        lock (_sync) _bufferingQuality = setting;
    }

    private int Generation() { lock (_sync) return _generation; }

    private BooleanSetting Store(int generation, BooleanSetting setting)
    {
        lock (_sync)
        {
            if (generation == _generation) _autoPlayNext = setting;
            return setting;
        }
    }
}
