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
/// <param name="Known">False until a read succeeded.</param>
public sealed record AudioLanguageSetting(string Language = "", bool DeviceOverride = false, bool Known = false);

/// <summary>
/// The playback settings, for bale-cli and the tests: a view of what Rust remembers (viewer_settings.rs), which also reads and
/// changes them.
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
    /// <summary>The profile the artwork settings are of (PlaybackSettingsFeed.Artwork.cs).</summary>
    private int _generation;

    private KnownPlaybackSettings Known => Native.Settings.Playback;

    /// <summary>Last known auto-play value; defaults to on (the server's default) before a read.</summary>
    public BooleanSetting AutoPlayNext => Known.AutoPlayNext;

    /// <summary>Last known <c>playback.auto_play_next</c> and <c>playback.next_up_enabled</c> together.</summary>
    public NextEpisodeSetting NextEpisode
    {
        get
        {
            var (autoPlay, enabled) = (Known.AutoPlayNext, Known.NextUpEnabled);
            return new(!enabled.Value ? NextEpisodeMode.Off : autoPlay.Value ? NextEpisodeMode.AutoPlay : NextEpisodeMode.Ask,
                autoPlay.DeviceOverride || enabled.DeviceOverride, enabled.Known);
        }
    }

    /// <summary>
    /// Last known Skip Intros mode (TvSettingsScreen.kt's picker); <c>ask</c>, the contract default, before a read, as
    /// AndroidPlayerSettingsStore.kt's introSkipModeFlow starts. The player reads it on every tick, so a change made in
    /// Settings or a read that lands mid-intro re-evaluates the intro at once (IntroAutoSkipController.kt).
    /// </summary>
    public IntroSkipSetting IntroSkip => Known.IntroSkip;

    /// <summary>
    /// Last known Skip Credits switch (<c>playback.auto_skip_credits</c>, default off): on, the player skips each
    /// credits occurrence by itself once (silo-apple PlayerViewModel.swift CreditsAutoSkipPolicy).
    /// </summary>
    public BooleanSetting AutoSkipCredits => Known.AutoSkipCredits;

    /// <summary>Last known audio language.</summary>
    public AudioLanguageSetting AudioLanguage => Known.AudioLanguage;

    /// <summary>
    /// Last known Show Next Up lead: seconds before the end of the file the Up Next card opens (0 = only at the end).
    /// Defaults to 30 before a read, as the TV apps' settings stores do (TvPlayerViewModel.kt nextUpPromptSeconds,
    /// PlayerSettings.swift). Read with auto-play: both keys came with the first settings manifest.
    /// </summary>
    public IntegerSetting NextUpPromptSeconds => Known.NextUpPromptSeconds;

    internal PlaybackSettingsFeed(BaleCoreApi native) => Native = native;

    internal BaleCoreApi Native { get; }

    /// <summary>Last known buffering-quality mode.</summary>
    public BufferingQualitySetting BufferingQuality => Known.BufferingQuality;

    /// <summary>Another account or profile comes: none of its settings is known, those of the subtitles neither.</summary>
    public void Reset()
    {
        lock (_sync)
        {
            Native.ForgetSettings();
            _generation++;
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
        await Native.ReadPlaybackSettingsAsync(cancellationToken).ConfigureAwait(false);
        return AutoPlayNext;
    }
}
